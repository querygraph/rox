//! Emit ordinary word equations and independently wire up a Boolean
//! proof search. AnTT must accept each resulting term at the type generated
//! from the equations, whether or not the two encodings agree.
use crate::{
    blood::Function,
    circuit::{Certificate, Circuit, Id, OFF, ON, Tables, spend},
    expr::{Expr, Kind, Ty},
    word::{self, Library},
};
use anyhow::{Context, Result, bail, ensure};
use std::{fmt::Write, rc::Rc};

#[derive(Clone)]
pub struct Value {
    text: String,
    bits: Vec<Id>,
    /// Which value this is. Copies share it, and so do equal literals.
    /// A test between a value and itself disappears. The texts can't decide that, since they depend on the path to a term.
    origin: Rc<Option<u64>>,
}

impl Value {
    fn new(text: String, bits: Vec<Id>) -> Self {
        Self { text, bits, origin: Rc::new(None) }
    }
    fn is(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.origin, &other.origin) || (self.origin.is_some() && self.origin == other.origin)
    }
    fn bit(text: String, id: Id) -> Self {
        Self::new(text, vec![id])
    }
    fn lit(w: u8, v: u64) -> Self {
        let bits = (0..w).map(|i| ((v >> i) & 1) as Id).collect();
        Self { text: format!("({})", qualify(&word::literal(w, v))), bits, origin: Rc::new(Some(v)) }
    }
    fn wire(&self) -> Id {
        debug_assert_eq!(self.bits.len(), 1);
        self.bits[0]
    }
    fn width(&self) -> u8 {
        self.bits.len() as u8
    }
    fn yes() -> Self {
        Self::bit("W.on".into(), ON)
    }
    fn bind(self, name: &str, width: u8, v: &str) -> Self {
        Self { text: format!("(let {name} : W.{} = {v} in {})", word::ty(width), self.text), ..self }
    }
}

pub(crate) fn qualify(s: &str) -> String {
    s.replace("zero", "W.zero").replace("off", "W.off").replace("on", "W.on")
}

struct Eval {
    value: Value,
    safe: Value,
}

impl Eval {
    fn pure(value: Value) -> Self {
        Self { value, safe: Value::yes() }
    }
}

fn conj(c: &mut Circuit, x: Value, y: Value) -> Value {
    if x.text == "W.on" {
        return y;
    }
    if y.text == "W.on" {
        return x;
    }
    Value::bit(format!("(W.and1 {} {})", x.text, y.text), c.and(x.wire(), y.wire()))
}

fn choose(c: &mut Circuit, t: &Value, x: &Value, y: &Value) -> Value {
    let bits = x.bits.iter().zip(&y.bits).map(|(&a, &b)| c.sel(t.wire(), b, a)).collect();
    Value::new(format!("(W.choose{} {} {} {})", x.width(), t.text, x.text, y.text), bits)
}

fn implies(c: &mut Circuit, condition: &Value, then: Value) -> Value {
    if condition.text == "W.on" || then.text == "W.on" {
        return then;
    }
    choose(c, condition, &then, &Value::yes())
}

fn eq(c: &mut Circuit, x: &[Id], y: &[Id]) -> Id {
    if x.len() == 1 {
        return c.eq(x[0], y[0]);
    }
    c.meet(x, y);
    let h = x.len() / 2;
    let l = eq(c, &x[..h], &y[..h]);
    let r = eq(c, &x[h..], &y[h..]);
    c.and(l, r)
}

fn cmp(c: &mut Circuit, a: &Value, b: &Value, tie: bool) -> Value {
    if tie {
        // Then a proof has one comparison for `a <= b` and `b < a`.
        let less = cmp(c, b, a, false);
        return Value::bit(format!("(W.inv1 {})", less.text), c.inv(less.wire()));
    }
    c.meet(&a.bits, &b.bits);
    let mut rest = OFF;
    for (&x, &y) in a.bits.iter().zip(&b.bits) {
        let l = c.sel(y, rest, ON);
        let h = c.sel(y, OFF, rest);
        rest = c.sel(x, l, h);
    }
    c.compared(rest);
    Value::bit(format!("(W.cmp{} {} {} W.off)", a.width(), a.text, b.text), rest)
}

fn arithmetic(c: &mut Circuit, op: &str, a: &Value, b: &Value) -> Eval {
    let sub = op == "-" || op == "wrapping_sub";
    let name = if sub { "sub" } else { "add" };
    c.meet(&a.bits, &b.bits);
    let mut carry = if sub { ON } else { OFF };
    let mut bits = vec![];
    for (&x, &y) in a.bits.iter().zip(&b.bits) {
        let y = if sub { c.inv(y) } else { y };
        let xy = c.xor(x, y);
        bits.push(c.xor(xy, carry));
        let ab = c.and(x, y);
        let cc = c.and(xy, carry);
        carry = c.or(ab, cc);
    }
    let w = a.width();
    let text = format!("(W.{name}{w} {} {})", a.text, b.text);
    let safe = if op.starts_with("wrapping_") {
        Value::yes()
    } else if sub {
        // Code often tests just this before it subtracts.
        cmp(c, b, a, true)
    } else {
        c.compared(carry);
        Value::bit(format!("(W.{name}Ok{w} {} {})", a.text, b.text), c.inv(carry))
    };
    Eval { value: Value::new(text, bits), safe }
}

fn fixed_shift(lib: &mut Library, x: &Value, count: u8, left: bool) -> Value {
    let w = x.width();
    let offset = if left { -(count as i8) } else { count as i8 };
    let name = lib.projection(w, offset, w);
    let bits = (0..w)
        .map(|out| {
            let src = rats_layout::source_bit(w, count, out, left);
            x.bits.get(usize::from(src)).copied().unwrap_or(OFF)
        })
        .collect();
    Value::new(format!("(W.{name} {})", x.text), bits)
}

fn shift(c: &mut Circuit, lib: &mut Library, x: &Value, count: &Value, left: bool, kind: &Kind) -> Eval {
    let w = x.width();
    let bound = Value::lit(count.width(), u64::from(w));
    let safe = cmp(c, count, &bound, false);
    if let Kind::Lit(n) = *kind {
        let value = if rats_layout::shift_ok(w, n) { fixed_shift(lib, x, n as u8, left) } else { Value::lit(w, 0) };
        return Eval { value, safe };
    }

    // A barrel shifter needs only log2(w) stages. Bind each stage once
    // so the AnTT term stays small even when the input is another shift.
    let mut text = format!("(let stage0 : W.W{w} = {} in let amount : W.W{} = {} in ", x.text, count.width(), count.text);
    let amount = Value::new("amount".into(), count.bits.clone());
    let mut stage = Value::new("stage0".into(), x.bits.clone());
    for i in 0..w.ilog2() {
        let selector = Value::bit(word::path("amount".into(), count.width(), i as u8, 1), count.bits[i as usize]);
        let moved = fixed_shift(lib, &stage, 1 << i, left);
        let next = choose(c, &selector, &moved, &stage);
        let name = format!("stage{}", i + 1);
        write!(text, "let {name} = {} in ", next.text).unwrap();
        stage = Value::new(name, next.bits);
    }
    // Keep high count bits in the bound. The value on a trapping path
    // is zero in the model and cannot discharge the safety question.
    let valid = cmp(c, &amount, &bound, false);
    let mut value = choose(c, &valid, &stage, &Value::lit(w, 0));
    value.text = format!("{text}{})", value.text);
    Eval { value, safe }
}

/// Most claims don't depend on what a large product is, and its circuit alone can be too large for a proof.
fn product(c: &mut Circuit, lib: &mut Library, a: &Value, b: &Value, literal: Option<u64>, wrapping: bool) -> Result<Eval> {
    let mut all = multiply(c, lib, a, b, literal, wrapping);
    let w = a.width();
    if w >= 32 && literal.is_none_or(|n| n.count_ones() > 2) {
        c.products += 1;
        // A guard may exclude the entire branch that checks the carries.
        // Let the proof reason about the conjunction as a single condition.
        c.compared(all.safe.wire());
        if c.opaque {
            let text = all.value.text.clone();
            all.value.bits = c.read(PRODUCT + usize::from(w), vec![a.bits.clone(), b.bits.clone()], |c| closed(c, text), w, false)?;
        }
    }
    Ok(all)
}

/// No parameter has this number.
const PRODUCT: usize = 1 << 20;

/// Add the shifted copies of `a` that the bits of `b` select. The exact product
/// fits if no copy loses a bit and no sum carries, since nothing is negative.
/// For a literal `n` that is the same as `a <= MAX / n`, which has a short proof.
fn multiply(c: &mut Circuit, lib: &mut Library, a: &Value, b: &Value, literal: Option<u64>, wrapping: bool) -> Eval {
    let w = a.width();
    let t = word::ty(w);
    let mut text = format!("(let factor : W.{t} = {} in let times : W.{t} = {} in ", a.text, b.text);
    let factor = Value::new("factor".into(), a.bits.clone());
    let zero = Value::lit(w, 0);
    let mut sum = zero.clone();
    let mut safe = Value::yes();
    let bound = literal.filter(|&n| !wrapping && n > 1);
    let stepwise = !wrapping && literal.is_none();
    for i in 0..w {
        if literal.is_some_and(|n| (n >> i) & 1 == 0) {
            continue;
        }
        let bit = Value::bit(word::path("times".into(), w, i, 1), b.bits[usize::from(i)]);
        let moved = if i == 0 { factor.clone() } else { fixed_shift(lib, &factor, i, true) };
        let part = if literal.is_some() { moved } else { choose(c, &bit, &moved, &zero) };
        write!(text, "let part{i} : W.{t} = {} in ", part.text).unwrap();
        let part = Value::new(format!("part{i}"), part.bits);
        if stepwise && i > 0 {
            let lost = fixed_shift(lib, &factor, w - i, false);
            let none = Value::bit(format!("(W.eq{w} {} {})", lost.text, zero.text), eq(c, &lost.bits, &zero.bits));
            let fits = implies(c, &bit, none);
            safe = conj(c, safe, fits);
        }
        if sum.text == zero.text {
            sum = part;
            continue;
        }
        let next = arithmetic(c, if wrapping { "wrapping_add" } else { "+" }, &sum, &part);
        if stepwise {
            safe = conj(c, safe, next.safe);
        }
        write!(text, "let sum{i} : W.{t} = {} in ", next.value.text).unwrap();
        sum = Value::new(format!("sum{i}"), next.value.bits);
    }
    if let Some(n) = bound {
        return Eval { value: Value::new(format!("{text}{})", sum.text), sum.bits), safe: cmp(c, a, &Value::lit(w, (u64::MAX >> (64 - w)) / n), true) };
    }
    if safe.text != "W.on" {
        safe.text = format!("{text}{})", safe.text);
    }
    sum.text = format!("{text}{})", sum.text);
    Eval { value: sum, safe }
}

fn literal(e: &Expr) -> Option<u64> {
    if let Kind::Lit(n) = e.kind { Some(n) } else { None }
}

fn operation(c: &mut Circuit, op: &str, a: &Value, b: &Value) -> Result<Eval> {
    let w = a.width();
    let value = match op {
        "==" | "!=" => {
            let s = format!("(W.eq{w} {} {})", a.text, b.text);
            let id = eq(c, &a.bits, &b.bits);
            // Which variant an enum has takes few bits, and there one answer excludes the others.
            if w >= 16 {
                c.compared(id);
            }
            if op == "==" { Value::bit(s, id) } else { Value::bit(format!("(W.inv1 {s})"), c.inv(id)) }
        }
        "<" | "<=" => cmp(c, a, b, op == "<="),
        ">" | ">=" => cmp(c, b, a, op == ">="),
        "&" | "|" | "^" | "&&" | "||" => {
            type Gate = fn(&mut Circuit, Id, Id) -> Id;
            let (func, f): (&str, Gate) = match op {
                "|" | "||" => ("or", Circuit::or),
                "&" | "&&" => ("and", Circuit::and),
                _ => ("xor", Circuit::xor),
            };
            if w > 1 {
                c.meet(&a.bits, &b.bits);
            }
            let text = format!("(W.{func}{w} {} {})", a.text, b.text);
            let bits = a.bits.iter().zip(&b.bits).map(|(&x, &y)| f(c, x, y)).collect();
            Value::new(text, bits)
        }
        "+" | "-" | "wrapping_add" | "wrapping_sub" => return Ok(arithmetic(c, op, a, b)),
        _ => bail!("unsupported operator {op}"),
    };
    Ok(Eval::pure(value))
}

/// A word, or the parts of a tuple, struct or enum.
#[derive(Clone)]
enum Tree {
    Word(Value),
    Parts(Vec<Tree>),
    /// A sequence that a parameter holds, at these indexes.
    Seq {
        element: Rc<Ty>,
        numbers: Vec<Option<usize>>,
        index: Vec<Value>,
    },
    /// Copies of one value.
    Fill(Value, Box<Tree>),
    /// The element at an index is this one.
    Put(Box<Tree>, Value, Box<Tree>),
    Sized(Box<Tree>, Value),
    /// The first sequence if the bit is on.
    Either(Value, Box<Tree>, Box<Tree>),
}

impl Tree {
    fn word(&self) -> Result<&Value> {
        if let Tree::Word(v) = self { Ok(v) } else { bail!("expected a word") }
    }

    fn words(&self) -> Vec<&Value> {
        match self {
            Tree::Word(v) => vec![v],
            Tree::Parts(ts) => ts.iter().flat_map(Tree::words).collect(),
            _ => vec![],
        }
    }

    fn change(self, f: &mut dyn FnMut(Value) -> Value) -> Self {
        match self {
            Tree::Word(v) => Tree::Word(f(v)),
            Tree::Parts(ts) => Tree::Parts(ts.into_iter().map(|t| t.change(f)).collect()),
            // An index can use a local name.
            Tree::Seq { element, numbers, index } => Tree::Seq { element, numbers, index: index.into_iter().map(&mut *f).collect() },
            Tree::Fill(n, x) => Tree::Fill(f(n), Box::new(x.change(f))),
            Tree::Put(s, i, x) => Tree::Put(Box::new(s.change(f)), f(i), Box::new(x.change(f))),
            Tree::Sized(s, n) => Tree::Sized(Box::new(s.change(f)), f(n)),
            Tree::Either(t, a, b) => Tree::Either(f(t), Box::new(a.change(f)), Box::new(b.change(f))),
        }
    }

    /// Whether two sequences come from the same steps.
    fn alike(&self, other: &Self) -> bool {
        match (self, other) {
            (Tree::Word(x), Tree::Word(y)) => x.is(y),
            (Tree::Parts(x), Tree::Parts(y)) => x.len() == y.len() && x.iter().zip(y).all(|(x, y)| x.alike(y)),
            (Tree::Seq { numbers: a, index: i, .. }, Tree::Seq { numbers: b, index: j, .. }) => {
                a == b && i.len() == j.len() && i.iter().zip(j).all(|(i, j)| i.is(j))
            }
            (Tree::Fill(n, x), Tree::Fill(m, y)) => n.is(m) && x.alike(y),
            (Tree::Put(s, i, x), Tree::Put(t, j, y)) => i.is(j) && x.alike(y) && s.alike(t),
            (Tree::Sized(s, n), Tree::Sized(t, m)) => n.is(m) && s.alike(t),
            (Tree::Either(t, a, b), Tree::Either(u, x, y)) => t.is(u) && a.alike(x) && b.alike(y),
            _ => false,
        }
    }

    /// The length of all terms in it.
    fn size(&self) -> usize {
        match self {
            Tree::Word(v) => v.text.len(),
            Tree::Parts(ts) => ts.iter().map(Tree::size).sum(),
            Tree::Seq { index, .. } => index.iter().map(|v| v.text.len()).sum(),
            Tree::Fill(n, x) => n.text.len() + x.size(),
            Tree::Put(s, i, x) => i.text.len() + s.size() + x.size(),
            Tree::Sized(s, n) => n.text.len() + s.size(),
            Tree::Either(t, a, b) => t.text.len() + a.size() + b.size(),
        }
    }

    /// This value on one side of a test, as the whole term has it with the test decided. `a` and `b` are both sides there.
    fn side(self, a: &Self, b: &Self, yes: bool) -> Self {
        match (self, a, b) {
            (Tree::Word(v), Tree::Word(x), Tree::Word(y)) => Tree::Word(if x.is(y) { v } else { held(Value::new(v.text, v.bits)) }),
            (Tree::Parts(vs), Tree::Parts(x), Tree::Parts(y)) => {
                Tree::Parts(vs.into_iter().zip(x.iter().zip(y)).map(|(v, (x, y))| v.side(x, y, yes)).collect())
            }
            (v, a, b) if a.alike(b) => v,
            (v, _, b) if yes => Tree::Either(Value::bit("(W.on)".into(), ON), Box::new(v), Box::new(b.clone())),
            (v, a, _) => Tree::Either(Value::bit("(W.off)".into(), OFF), Box::new(a.clone()), Box::new(v)),
        }
    }

    /// Like `change`, but only for words outside of sequences.
    fn change_words(self, f: &mut impl FnMut(Value) -> Value) -> Self {
        match self {
            Tree::Word(v) => Tree::Word(f(v)),
            Tree::Parts(ts) => Tree::Parts(ts.into_iter().map(|t| t.change_words(f)).collect()),
            seq => seq,
        }
    }

    fn choose(c: &mut Circuit, t: &Value, x: &Self, y: &Self) -> Result<Self> {
        Ok(match (x, y) {
            (Tree::Word(x), Tree::Word(y)) => Tree::Word(if x.is(y) { x.clone() } else { choose(c, t, x, y) }),
            (Tree::Parts(x), Tree::Parts(y)) if x.len() == y.len() => {
                Tree::Parts(x.iter().zip(y).map(|(x, y)| Self::choose(c, t, x, y)).collect::<Result<_>>()?)
            }
            (Tree::Word(_) | Tree::Parts(_), _) | (_, Tree::Word(_) | Tree::Parts(_)) => bail!("the branches differ in shape"),
            (x, y) if x.alike(y) => x.clone(),
            (x, y) => Tree::Either(t.clone(), Box::new(x.clone()), Box::new(y.clone())),
        })
    }

    /// Fields of the other variants never count.
    fn same(c: &mut Circuit, ty: &Ty, x: &Self, y: &Self) -> Result<Value> {
        let (x, y) = match (x, y) {
            (Tree::Word(x), Tree::Word(y)) => return Ok(operation(c, "==", x, y)?.value),
            (Tree::Parts(x), Tree::Parts(y)) => (x, y),
            _ => bail!("a comparison of different shapes"),
        };
        let mut all = Value::yes();
        for (i, part) in ty.parts().iter().enumerate() {
            let mut one = Self::same(c, part, &x[i], &y[i])?;
            if matches!(ty, Ty::Enum(_)) && i > 0 {
                let here = operation(c, "==", x[0].word()?, &Value::lit(8, i as u64 - 1))?.value;
                one = implies(c, &here, one);
            }
            all = conj(c, all, one);
        }
        Ok(all)
    }
}

#[derive(Clone)]
struct Outcome {
    value: Tree,
    safe: Value,
}

/// The values of the slots, innermost last.
type Env = Vec<(usize, Tree)>;

/// Whether a name of the model stands in a term.
fn names(text: &str, name: &str) -> bool {
    let part = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    text.match_indices(name).any(|(i, _)| {
        let before = i.checked_sub(1).map(|i| text.as_bytes()[i]);
        let after = text.as_bytes().get(i + name.len()).copied();
        !before.is_some_and(|b| part(b) || b == b'.') && !after.is_some_and(part)
    })
}

const TOO_LONG: usize = 1 << 20;

fn eval(c: &mut Circuit, lib: &mut Library, e: &Expr, env: &mut Env) -> Result<Outcome> {
    let word = |Eval { value, safe }: Eval| Outcome { value: Tree::Word(value), safe };
    let result = match &e.kind {
        Kind::Lit(x) => word(Eval::pure(Value::lit(e.word()?, *x))),
        Kind::Var(i) => {
            let (_, value) = env.iter().rev().find(|(slot, _)| slot == i).context("a local without a value")?;
            Outcome { value: value.clone(), safe: Value::yes() }
        }
        Kind::Unary(op, x) if op == "duty" => Outcome { value: Tree::Word(duty(c, lib, x, env)?), safe: Value::yes() },
        Kind::Unary(op, x) => {
            let Outcome { value, safe } = eval(c, lib, x, env)?;
            let (a, w) = (value.word()?.clone(), e.word()?);
            let value = if op == "cast" {
                let name = lib.projection(a.width(), 0, w);
                let mut bits = a.bits;
                bits.resize(w as usize, OFF);
                Value::new(format!("(W.{name} {})", a.text), bits)
            } else {
                let text = format!("(W.inv{w} {})", a.text);
                let bits = a.bits.into_iter().map(|id| c.inv(id)).collect();
                Value::new(text, bits)
            };
            word(Eval { value, safe })
        }
        Kind::Binary(op, x, y) => {
            let a = eval(c, lib, x, env)?;
            let b = eval(c, lib, y, env)?;
            if op == "same" {
                // Of two sequences only the same steps tell. Then nothing about them is left to prove.
                let value = if a.value.alike(&b.value) {
                    Value::yes()
                } else {
                    Tree::same(c, &x.ty, &a.value, &b.value).unwrap_or_else(|_| Value::bit("(W.off)".into(), OFF))
                };
                return Ok(word(Eval { value, safe: conj(c, a.safe, b.safe) }));
            }
            if !matches!(x.ty, Ty::Word(_)) {
                let same = Tree::same(c, &x.ty, &a.value, &b.value)?;
                let value = if op == "==" { same } else { Value::bit(format!("(W.inv1 {})", same.text), c.inv(same.wire())) };
                return Ok(word(Eval { value, safe: conj(c, a.safe, b.safe) }));
            }
            let (left, right) = (a.value.word()?, b.value.word()?);
            let Eval { value, safe } = match op.as_str() {
                "<<" | ">>" => shift(c, lib, left, right, op == "<<", &y.kind),
                "*" | "wrapping_mul" => {
                    // Multiplication commutes, and a literal needs far fewer sums.
                    let wrapping = op != "*";
                    match (literal(x), literal(y)) {
                        (Some(n), None) => product(c, lib, right, left, Some(n), wrapping)?,
                        (_, n) => product(c, lib, left, right, n, wrapping)?,
                    }
                }
                _ => operation(c, op, left, right)?,
            };
            let rhs = match op.as_str() {
                "&&" => implies(c, left, b.safe),
                "||" if b.safe.text != "W.on" => choose(c, left, &Value::yes(), &b.safe),
                _ => b.safe,
            };
            let both = conj(c, a.safe, rhs);
            word(Eval { value, safe: conj(c, both, safe) })
        }
        Kind::If(t, x, y) => {
            let (test, read) = reading(c, lib, t, env)?;
            let a = c.given(t, true, env.len(), |c| eval(c, lib, x, env))?;
            let b = c.given(t, false, env.len(), |c| eval(c, lib, y, env))?;
            let both = sides(c, test.value.word()?, &a, &b)?;
            let safe = read.iter().fold(both.safe, |safe, given| implies(c, given, safe));
            Outcome { value: both.value, safe: conj(c, test.safe, safe) }
        }
        Kind::Let(slot, init, body) => {
            let (a, read) = reading(c, lib, init, env)?;
            let name = format!("v{}", env.len());
            // Each word of a larger value has a name of its own.
            let mut bound = vec![];
            let mut parts = 0;
            let single = matches!(a.value, Tree::Word(_));
            let inner = a.value.change(&mut |v| {
                let name = if single { name.clone() } else { format!("{name}_{parts}") };
                parts += 1;
                if !single && !v.text.contains(' ') {
                    return v;
                }
                bound.push((name.clone(), v.width(), v.text.clone()));
                Value { text: name, ..v }
            });
            env.push((*slot, inner));
            let locals = c.locals.len();
            c.locals.extend(bound.iter().map(|(name, w, text)| (name.clone(), *w, text.clone())));
            let b = eval(c, lib, body, env)?;
            c.locals.truncate(locals);
            env.pop();
            let wrap =
                |v: Value| bound.iter().rev().filter(|(name, ..)| single || names(&v.text, name)).fold(v.clone(), |v, (name, w, text)| v.bind(name, *w, text));
            let keep = single && matches!(b.value, Tree::Word(_));
            let value = b.value.change(&mut |v| if keep || bound.iter().any(|(name, ..)| names(&v.text, name)) { wrap(v) } else { v });
            let safe = if b.safe.text == "W.on" { b.safe } else { wrap(b.safe) };
            let safe = read.iter().fold(safe, |safe, given| implies(c, given, safe));
            Outcome { value, safe: conj(c, a.safe, safe) }
        }
        Kind::Assert(condition, body) => {
            let holds = duty(c, lib, condition, env)?;
            let b = eval(c, lib, body, env)?;
            Outcome { value: b.value, safe: conj(c, holds, b.safe) }
        }
        Kind::Tuple(items) => {
            let mut safe = Value::yes();
            let mut parts = vec![];
            for item in items {
                let part = eval(c, lib, item, env)?;
                safe = conj(c, safe, part.safe);
                parts.push(part.value);
            }
            Outcome { value: Tree::Parts(parts), safe }
        }
        Kind::Field(x, i) => {
            let Outcome { value, safe } = eval(c, lib, x, env)?;
            let Tree::Parts(mut parts) = value else { bail!("a word has no parts") };
            ensure!(*i < parts.len(), "missing part");
            Outcome { value: parts.swap_remove(*i), safe }
        }
        Kind::Len(x) => {
            let a = eval(c, lib, x, env)?;
            Outcome { value: Tree::Word(a.value.length(c)?), safe: a.safe }
        }
        Kind::Index(x, i) => {
            let a = eval(c, lib, x, env)?;
            let i = eval(c, lib, i, env)?;
            let at = i.value.word()?.clone();
            let inside = a.value.inside(c, &at)?;
            let value = a.value.item(c, &at)?;
            let safe = conj(c, a.safe, i.safe);
            Outcome { value, safe: conj(c, safe, inside) }
        }
        Kind::Fill(n, x) => {
            let n = eval(c, lib, n, env)?;
            let x = eval(c, lib, x, env)?;
            Outcome { value: Tree::Fill(n.value.word()?.clone(), Box::new(x.value)), safe: conj(c, n.safe, x.safe) }
        }
        Kind::Put(s, i, x) => {
            let s = eval(c, lib, s, env)?;
            let i = eval(c, lib, i, env)?;
            let x = eval(c, lib, x, env)?;
            let at = i.value.word()?.clone();
            let inside = s.value.inside(c, &at)?;
            let safe = conj(c, s.safe, i.safe);
            let safe = conj(c, safe, x.safe);
            Outcome { value: Tree::Put(Box::new(s.value), at, Box::new(x.value)), safe: conj(c, safe, inside) }
        }
        Kind::Sized(s, n) => {
            let s = eval(c, lib, s, env)?;
            let n = eval(c, lib, n, env)?;
            let safe = conj(c, s.safe, n.safe);
            let mut base = s.value;
            // An older length no longer counts.
            while let Tree::Sized(older, _) = base {
                base = *older;
            }
            Outcome { value: Tree::Sized(Box::new(base), n.value.word()?.clone()), safe }
        }
        Kind::Every(slot, of, holds) => {
            // It holds for all elements, so also for those that the code reads. More than these no proof needs.
            let of = eval(c, lib, of, env)?.value;
            // The elements that it looks at itself are not among those that the code reads.
            let meeting = c.meeting.take();
            let mut all = Value::yes();
            // Of an element, a choice or a changed sequence nothing would be looked at, and a silent `yes` says that nobody has to.
            ensure!(
                matches!(&of, Tree::Seq { index, .. } if index.is_empty()),
                "unsupported condition on every element of something other than a parameter, a field or a result"
            );
            if let Tree::Seq { numbers, .. } = &of {
                // Before the code was read, one element stands for the question whether any input meets the clause.
                if !c.about.contains(numbers) {
                    c.about.push(numbers.clone());
                }
                let first = (numbers.clone(), Value::lit(64, 0));
                let items = c.items.clone();
                for (_, at) in std::iter::once(&first).filter(|_| items.is_empty()).chain(&items).filter(|(of, _)| of == numbers) {
                    c.used += 1;
                    let item = of.item(c, at)?;
                    env.push((*slot, item));
                    let one = eval(c, lib, holds, env);
                    env.pop();
                    let inside = of.inside(c, at)?;
                    let one = implies(c, &inside, one?.value.word()?.clone());
                    all = conj(c, all, one);
                }
            }
            c.meeting = meeting;
            Outcome { value: Tree::Word(all), safe: Value::yes() }
        }
        Kind::List(_) => bail!("a list has no type"),
        Kind::Open(name, _) => bail!("variant {name} has no type"),
    };
    let size = result.safe.text.len() + result.value.size();
    // The terms are copied at each step, so their size is what this costs.
    spend(1 + size / 256)?;
    ensure!(size < TOO_LONG, "the model is too large");
    Ok(result)
}

pub struct Model {
    /// Position among the written ensures, only at a safe, admitted
    /// counterexample to the joint postcondition.
    pub first_false: Option<usize>,
    pub library: String,
    pub code: String,
    pub goals: String,
    pub claims: Vec<Claim>,
    pub params: String,
    pub quant: String,
    pub spec: Option<String>,
    pub proof: Option<String>,
    pub foreign: Option<crate::lox::Foreign>,
    pub extra: &'static str,
    /// What the report has to say if Box can't tell whether any input is admitted.
    pub unsure: Option<String>,
    pub inputs: Vec<Input>,
}

pub struct Claim {
    pub id: String,
    pub text: String,
    pub cert: Result<Certificate>,
    /// Both results, for an equality that fails at the certificate's input.
    pub results: Option<(u64, u64)>,
    /// What the function returns there, for a clause that fails although the function returns.
    pub returned: Vec<(String, String)>,
    /// Of several `ensures`, the first that is false at the certificate's input, where the function returns there.
    pub broken: Option<String>,
}

/// The question of a claim that says nothing about traps or an end.
pub const RETURNING: &str = "if the function returns normally, the result satisfies ";

/// The precondition is defined, and with it the body and the clause are too.
fn whole(c: &mut Circuit, pre: &Eval, body: Value, post: Value) -> Value {
    let safe = conj(c, body, post);
    let guarded = implies(c, &pre.value, safe);
    conj(c, pre.safe.clone(), guarded)
}

/// Both sides of a test as one proof.
fn join(choice: &str, either: &str, test: &Value, p: Certificate, q: Certificate) -> Result<Certificate> {
    let (answer, tables) = match (p.answer, q.answer) {
        (Ok(t), Ok(e)) => {
            let text = format!("  Word.byTest {} (λ {choice}. {either})\n    (\n{t})\n    (\n{e})", test.text);
            // A search without the text has to stop at the same place, so this counts steps.
            ensure!(p.steps + q.steps <= JOINED, "the proof is too large");
            (Ok(text), Tables::new())
        }
        (Err(v), _) => (Err(v), p.tables),
        (_, Err(v)) => (Err(v), q.tables),
    };
    Ok(Certificate { nodes: p.nodes + q.nodes, steps: p.steps + q.steps, answer, tables })
}

/// A proof of a claim on each path through the body, for when one diagram of all paths is too large.
struct Paths<'a> {
    post: &'a Expr,
    pre: &'a Eval,
    /// The bit for the earlier claim about safety, for the claim that the clause holds. Nothing for the claim about safety itself.
    safe: Option<Value>,
    inputs: usize,
    leaves: usize,
    /// The slot of the result in the clause.
    out: usize,
    /// How many parameters there are.
    slots: usize,
    /// Whether to follow the paths inside a value too, such as those of a call.
    deep: bool,
    /// Whether to prove each thing that has to hold on its own, and the rest with it given.
    single: bool,
    /// Whether the claim is just that the expression is true.
    bare: bool,
}

/// What is left to do with the value of an expression, innermost last.
#[derive(Clone)]
enum Rest<'a> {
    /// It goes in a slot for this body.
    /// With how many clauses about every element hold there.
    /// With what may be assumed after it, for the elements that the expression reads.
    Bind(usize, &'a Expr, usize, Vec<Value>),
    /// This has to hold as well.
    Also(Value),
    /// The rest may assume this.
    Given(Value),
    /// It is one side of a test, the first or the second. These are both, as the whole term has them.
    Side(Rc<(Outcome, Outcome)>, bool),
}

/// The slot of a value, the expression that comes after it, and what that may assume.
type Next<'e> = (usize, &'e Expr, Vec<Value>);

/// A constant that the whole term has only behind a test. No rule may fold it away, since the kernels compare the two terms.
fn held(v: Value) -> Value {
    if v.text == "W.on" { Value { text: "(W.on)".into(), ..v } } else { v }
}

/// The two sides of a test, with the test itself evaluated elsewhere.
fn sides(c: &mut Circuit, on: &Value, a: &Outcome, b: &Outcome) -> Result<Outcome> {
    let value = match (&a.value, &b.value) {
        // A part of a larger value is chosen like this too, so the same expression has the same text there.
        (Tree::Word(x), Tree::Word(y)) if x.text != y.text => Tree::Word(choose(c, on, x, y)),
        (x, y) => Tree::choose(c, on, x, y)?,
    };
    let safe = if a.safe.text == "W.on" && b.safe.text == "W.on" { Value::yes() } else { choose(c, on, &a.safe, &b.safe) };
    Ok(Outcome { value, safe })
}

const MAX_PATHS: usize = 48;
/// The most steps of the proofs of all paths together. The kernels took a minute for 43,000 steps.
const JOINED: usize = 128_000;

impl Paths<'_> {
    /// The claim about the function, if this is what its body gives.
    fn claim(&self, c: &mut Circuit, lib: &mut Library, all: Outcome, env: &Env) -> Result<Value> {
        if self.bare {
            return Ok(conj(c, all.safe, all.value.word()?.clone()));
        }
        // The clause sees the parameters and then the result.
        let result = all.value.change_words(&mut held);
        let mut scope = env[..self.slots].to_vec();
        scope.push((self.out, result));
        let post = eval(c, lib, self.post, &mut scope)?;
        Ok(if let Some(safe) = &self.safe {
            let holds = implies(c, &self.pre.value, post.value.word()?.clone());
            conj(c, safe.clone(), holds)
        } else {
            whole(c, self.pre, all.safe, post.safe)
        })
    }

    /// Do what is left up to the next body, and give that body.
    fn next<'e>(c: &mut Circuit, now: Outcome, rest: &mut Vec<Rest<'e>>) -> (Outcome, Option<Next<'e>>) {
        let Outcome { mut value, mut safe } = now;
        while let Some(step) = rest.pop() {
            match step {
                Rest::Bind(slot, body, clauses, read) => {
                    c.clauses.truncate(clauses);
                    return (Outcome { value, safe }, Some((slot, body, read)));
                }
                Rest::Given(given) => safe = implies(c, &given, safe),
                Rest::Also(first) => safe = conj(c, first, safe),
                Rest::Side(whole, yes) => {
                    let (a, b) = &*whole;
                    value = match value {
                        // A single word is never the same on both sides, even if it is.
                        Tree::Word(v) => Tree::Word(held(Value::new(v.text, v.bits))),
                        value => value.side(&a.value, &b.value, yes),
                    };
                    safe = if a.safe.text == "W.on" && b.safe.text == "W.on" { safe } else { held(safe) };
                }
            }
        }
        (Outcome { value, safe }, None)
    }

    /// The claim if the present expression has this value.
    fn complete<'e>(&self, c: &mut Circuit, lib: &mut Library, now: Outcome, env: &mut Env, rest: &[Rest<'e>]) -> Result<Value> {
        let (depth, mut rest, clauses) = (env.len(), rest.to_vec(), c.clauses.clone());
        let mut now = now;
        loop {
            let (value, next) = Self::next(c, now, &mut rest);
            let Some((slot, body, read)) = next else {
                env.truncate(depth);
                c.clauses = clauses;
                return self.claim(c, lib, value, env);
            };
            env.push((slot, value.value));
            rest.push(Rest::Also(value.safe));
            rest.extend(read.into_iter().rev().map(Rest::Given));
            now = eval(c, lib, body, env)?;
        }
    }

    fn prove<'e>(
        &mut self,
        c: &mut Circuit,
        lib: &mut Library,
        e: &'e Expr,
        env: &mut Env,
        rest: Vec<Rest<'e>>,
        path: &mut Vec<(Value, bool)>,
    ) -> Result<Certificate> {
        let (depth, clauses) = (env.len(), c.clauses.clone());
        let proof = self.step(c, lib, e, env, rest, path);
        env.truncate(depth);
        c.clauses = clauses;
        proof
    }

    fn step<'e>(
        &mut self,
        c: &mut Circuit,
        lib: &mut Library,
        e: &'e Expr,
        env: &mut Env,
        mut rest: Vec<Rest<'e>>,
        path: &mut Vec<(Value, bool)>,
    ) -> Result<Certificate> {
        // The goal under the conditions that lead here.
        let under = |goal: &str, path: &[(Value, bool)]| {
            path.iter().fold(
                goal.to_owned(),
                |goal, (test, yes)| if *yes { format!("(sel {} on {goal})", test.text) } else { format!("(sel {} {goal} on)", test.text) },
            )
        };
        match &e.kind {
            Kind::Let(slot, init, body) if self.deep => {
                let read = if c.clauses.is_empty() { vec![] } else { reading(c, lib, init, env)?.1 };
                rest.push(Rest::Bind(*slot, body, c.clauses.len(), read));
                self.prove(c, lib, init, env, rest, path)
            }
            Kind::Let(slot, init, body) => {
                // Without a name of its own, the value stays the same term for the kernels.
                let (init, read) = reading(c, lib, init, env)?;
                env.push((*slot, init.value));
                rest.push(Rest::Also(init.safe));
                rest.extend(read.into_iter().rev().map(Rest::Given));
                self.prove(c, lib, body, env, rest, path)
            }
            Kind::Assert(condition, body) => {
                let test = duty(c, lib, condition, env)?;
                let fact = if self.deep && test.wire() > ON { self.fact(c, lib, condition, &test, env) } else { None };
                if fact.is_none() && !self.single || test.wire() <= ON {
                    rest.push(Rest::Also(test));
                    return self.prove(c, lib, body, env, rest, path);
                }
                let choice = format!("choice{}", path.len());
                let mut open = rest.clone();
                open.push(Rest::Also(Value::bit(choice.clone(), test.wire())));
                let value = eval(c, lib, body, env)?;
                let either = under(&self.complete(c, lib, value.clone(), env, &open)?.text, path);
                ensure!(either.len() < TOO_LONG, "the proof is too large");
                if let Some((fact, steps, nodes)) = fact {
                    rest.push(Rest::Also(Value::bit("(W.on)".into(), ON)));
                    let p = self.prove(c, lib, body, env, rest, path)?;
                    ensure!(p.steps + steps <= JOINED, "the proof is too large");
                    let on = "(W.same {a = W.on})";
                    // As the test is on, both sides of it are.
                    let answer = p.answer.map(|p| {
                        format!(
                            "  let fact{choice} = (\n{fact}) in\n  W.byTest {} (λ {choice}. {either})\n    (W.progress fact{choice} {on} (\n{p}) {on})\n    (W.progress fact{choice} W.same {on} {on})\n",
                            test.text
                        )
                    });
                    return Ok(Certificate { nodes: p.nodes + nodes, steps: p.steps + steps, answer, tables: p.tables });
                }
                // Where it fails, nothing after it matters.
                let mut fails = rest.clone();
                fails.push(Rest::Also(Value::bit("(W.off)".into(), OFF)));
                self.leaves += 1;
                ensure!(self.leaves <= MAX_PATHS, "the function has too many paths for a proof of each");
                let formula = self.complete(c, lib, value, env, &fails)?.wire();
                let formula = c.sel(test.wire(), formula, ON);
                let goal = path.iter().fold(formula, |f, (test, yes)| if *yes { c.sel(test.wire(), ON, f) } else { c.sel(test.wire(), f, ON) });
                let q = c.certify_path(goal, self.inputs)?;
                rest.push(Rest::Also(Value::bit("(W.on)".into(), ON)));
                path.push((test.clone(), true));
                let p = self.prove(c, lib, body, env, rest, path);
                path.pop();
                join(&choice, &either, &test, p?, q)
            }
            Kind::If(test, left, right) => {
                let asked = test;
                let (test, read) = reading(c, lib, asked, env)?;
                rest.push(Rest::Also(test.safe));
                rest.extend(read.into_iter().rev().map(Rest::Given));
                let test = test.value.word()?.clone();
                let a = c.given(asked, true, env.len(), |c| eval(c, lib, left, env))?;
                let b = c.given(asked, false, env.len(), |c| eval(c, lib, right, env))?;
                if test.wire() <= ON {
                    // The kernels compute the test too, so the other side is not there for them.
                    let yes = test.wire() == ON;
                    rest.push(Rest::Side(Rc::new((a, b)), yes));
                    return c.given(asked, yes, env.len(), |c| self.prove(c, lib, if yes { left } else { right }, env, rest, path));
                }
                let choice = format!("choice{}", path.len());
                let open = Value::bit(choice.clone(), test.wire());
                let both = sides(c, &open, &a, &b)?;
                let either = under(&self.complete(c, lib, both, env, &rest)?.text, path);
                ensure!(either.len() < TOO_LONG, "the proof is too large");
                let whole = Rc::new((a, b));
                let mut proofs = vec![];
                for (yes, side) in [(true, left), (false, right)] {
                    let mut rest = rest.clone();
                    rest.push(Rest::Side(whole.clone(), yes));
                    path.push((test.clone(), yes));
                    let proof = c.given(asked, yes, env.len(), |c| self.prove(c, lib, side, env, rest, path));
                    path.pop();
                    proofs.push(proof?);
                }
                let (Some(q), Some(p)) = (proofs.pop(), proofs.pop()) else { bail!("missing branch") };
                join(&choice, &either, &test, p, q)
            }
            _ => {
                let value = eval(c, lib, e, env)?;
                let (value, next) = Self::next(c, value, &mut rest);
                if let Some((slot, body, read)) = next {
                    env.push((slot, value.value));
                    rest.push(Rest::Also(value.safe));
                    rest.extend(read.into_iter().rev().map(Rest::Given));
                    return self.prove(c, lib, body, env, rest, path);
                }
                self.leaves += 1;
                ensure!(self.leaves <= MAX_PATHS, "the function has too many paths for a proof of each");
                let formula = self.claim(c, lib, value, env)?.wire();
                let goal = path.iter().fold(formula, |f, (test, yes)| if *yes { c.sel(test.wire(), ON, f) } else { c.sel(test.wire(), f, ON) });
                c.certify_path(goal, self.inputs)
            }
        }
    }

    /// A proof that this condition holds here, by the paths inside it. Code that is checked for any arguments is such a condition.
    fn fact(&self, c: &mut Circuit, lib: &mut Library, condition: &Expr, test: &Value, env: &Env) -> Option<(String, usize, usize)> {
        if !matches!(condition.kind, Kind::Let(..) | Kind::If(..) | Kind::Assert(..)) {
            return None;
        }
        let mut found = None;
        for deep in [false, true] {
            let mut paths = Paths { post: self.post, pre: self.pre, safe: None, bare: true, leaves: 0, deep, single: false, ..*self };
            let mut env = env.clone();
            let open = if deep { condition.opened() } else { condition.clone() };
            // It has to be the very term that the claim has.
            let all = eval(c, lib, &open, &mut env).and_then(|now| paths.claim(c, lib, now, &env)).ok()?;
            if all.wire() != test.wire() {
                return None;
            }
            if let Ok(Certificate { answer: Ok(text), steps, nodes, .. }) = paths.prove(c, lib, &open, &mut env, vec![], &mut vec![]) {
                found = Some((text, steps, nodes));
                break;
            }
        }
        found
    }

    /// Try whole values first, and then the paths inside them.
    fn run(mut self, c: &mut Circuit, lib: &mut Library, body: &Expr, env: &Env) -> Result<Certificate> {
        let mut env = env[..self.slots].to_vec();
        let mut found = self.prove(c, lib, body, &mut env, vec![], &mut vec![]);
        if found.is_err() {
            (self.deep, self.leaves) = (true, 0);
            found = self.prove(c, lib, &body.opened(), &mut env, vec![], &mut vec![]);
        }
        // In a guess the claims are few, and this would take most of the work.
        if found.is_err() && !crate::circuit::guessing() {
            (self.deep, self.single, self.leaves) = (false, true, 0);
            found = self.prove(c, lib, body, &mut env, vec![], &mut vec![]);
        }
        let proof = found?;
        Ok(Certificate { answer: proof.answer.map(|text| text.replace("W.", "Word.")), ..proof })
    }
}

/// One word that a theorem is about.
#[derive(Clone)]
pub struct Input {
    pub name: String,
    pub width: u8,
    /// The names of the variants, if this is the tag of an enum.
    pub variants: Vec<String>,
    /// How many indexes it takes. The name has `[]` for each.
    pub depth: usize,
    pub length: bool,
    /// Whether the bits are a signed integer.
    pub signed: bool,
    /// Which of these indexes is into an array, with its length.
    pub sizes: Vec<(usize, u64)>,
    /// The tags around this word, with the variant that it belongs to.
    pub within: Vec<(String, usize)>,
}

impl Input {
    /// The model takes any tag beyond the last variant for the last one.
    pub fn variant(&self, value: u64) -> usize {
        (value as usize).min(self.variants.len().saturating_sub(1))
    }

    /// The argument that a counterexample gives for this word: a value, or a function that is zero elsewhere.
    fn witness(&self, number: usize, value: u64, tables: &Tables) -> String {
        if self.depth == 0 {
            return word::literal(self.width, value);
        }
        let known = tables.range((number, vec![])..(number + 1, vec![])).filter(|(_, v)| **v != 0);
        let body = known.fold(word::literal(self.width, 0), |rest, ((_, index), v)| {
            let same = index.iter().enumerate().map(|(k, at)| format!("(W.eq64 i{k} ({}))", word::literal(64, *at)));
            let same = same.reduce(|a, b| format!("(W.and1 {a} {b})")).unwrap_or_default();
            format!("W.choose{} {same} ({}) ({rest})", self.width, word::literal(self.width, *v))
        });
        format!("λ{}. {body}", (0..self.depth).map(|k| format!(" i{k}")).collect::<String>())
    }

    fn at(name: &str, index: &[u64]) -> String {
        index.iter().fold(name.to_owned(), |name, i| name.replacen("[]", &format!("[{i}]"), 1))
    }

    pub fn show(&self, value: u64) -> String {
        let value = if self.length { value & LONGEST } else { value };
        if !self.variants.is_empty() {
            format!(".{}", self.variants[self.variant(value)])
        } else if self.width == 1 {
            (value != 0).to_string()
        } else if self.signed {
            let above = 64 - u32::from(self.width);
            (((value << above) as i64) >> above).to_string()
        } else {
            value.to_string()
        }
    }
}

/// The words of a parameter, each with the name that a person can read.
fn inputs(ty: &Ty, name: String, within: &[(String, usize)], all: &mut Vec<Input>) {
    let depth = name.matches("[]").count();
    let mut push = |width, name: &str, variants| {
        all.push(Input { name: name.to_owned(), width, variants, depth, length: false, signed: false, sizes: vec![], within: within.to_vec() })
    };
    match ty {
        Ty::Word(w) => push(*w, &name, vec![]),
        Ty::Tuple(parts) => parts.iter().enumerate().for_each(|(i, t)| inputs(t, format!("{name}.{i}"), within, all)),
        Ty::Struct(s) if ty.signed().is_some() => {
            inputs(&s.fields[0].ty, name, within, all);
            all.last_mut().expect("a word").signed = true;
        }
        Ty::Struct(s) => s.fields.iter().for_each(|f| inputs(&f.ty, format!("{name}.{}", f.name), within, all)),
        Ty::Enum(e) => {
            push(8, &name, e.variants.iter().map(|(v, _)| v.clone()).collect());
            for (i, (variant, fields)) in e.variants.iter().enumerate() {
                let mut within = within.to_vec();
                within.push((name.clone(), i));
                fields.iter().for_each(|f| inputs(&f.ty, format!("{name}.{variant}.{}", f.name), &within, all));
            }
        }
        Ty::Seq(t) => {
            all.push(Input {
                name: format!("{name}.len()"),
                width: 64,
                variants: vec![],
                depth,
                length: true,
                signed: false,
                sizes: vec![],
                within: within.to_vec(),
            });
            inputs(t, format!("{name}[]"), within, all);
        }
        Ty::Array(t, n) => {
            let from = all.len();
            inputs(t, format!("{name}[]"), within, all);
            all[from..].iter_mut().for_each(|input| input.sizes.push((depth, *n)));
        }
        Ty::Variant | Ty::List | Ty::Opaque(_) | Ty::Map(_) => {}
    }
}

const UNREAD: &str = "(unread)";
/// No allocation reaches this many bytes on the supported targets, and each element has one at least.
const LONGEST: u64 = (1 << 48) - 1;
pub const LENGTHS: &str = "a slice or Vec has fewer than 2^48 elements";

/// How many words stand for a value. A sequence has its length, and then a function for each word of an element.
fn count(ty: &Ty) -> usize {
    match ty {
        Ty::Word(_) => 1,
        Ty::Seq(t) => 1 + count(t),
        Ty::Array(t, _) => count(t),
        _ => ty.parts().iter().map(count).sum(),
    }
}

/// A term with the local names that it uses.
fn closed(c: &Circuit, inner: String) -> String {
    let all = c.locals.iter().rev().fold(
        inner,
        |all, (name, w, init)| {
            if names(&all, name) { format!("let {name} : W.{} = {init} in {all}", word::ty(*w)) } else { all }
        },
    );
    all.replace("W.", "Word.").replace("(value", "(Code.value")
}

impl Circuit {
    /// Note that the code reads this element, for the conditions on every element.
    fn met(&mut self, of: &[Option<usize>], at: &Value) {
        if let Some(met) = &mut self.meeting
            && !met.iter().any(|(o, a): &(Vec<Option<usize>>, Value)| o == of && a.bits == at.bits)
        {
            let text = self.locals.iter().rev().fold(at.text.clone(), |all, (name, w, init)| {
                if names(&all, name) { format!("(let {name} : W.{} = {init} in {all})", word::ty(*w)) } else { all }
            });
            met.push((of.to_vec(), Value { text, bits: at.bits.clone(), origin: at.origin.clone() }));
        }
    }
}

impl Circuit {
    /// Do this where the test came out like this. If it is a clause about every element, that holds there.
    fn given<T>(&mut self, test: &Expr, yes: bool, known: usize, act: impl FnOnce(&mut Self) -> T) -> T {
        let clause = match &test.kind {
            Kind::Unary(op, clause) if op == "!" && !yes => clause,
            _ if yes => test,
            _ => return act(self),
        };
        if self.items.is_empty() || !clause.every() {
            return act(self);
        }
        self.clauses.push((Rc::new(clause.clone()), known));
        let done = act(self);
        self.clauses.pop();
        done
    }
}

/// What has to hold, under the clause for just the elements that it reads. The claim assumes the clause anyway,
/// but with all of its elements in each diagram the diagrams get large.
fn duty(c: &mut Circuit, lib: &mut Library, condition: &Expr, env: &mut Env) -> Result<Value> {
    if c.clauses.is_empty() {
        let a = eval(c, lib, condition, env)?;
        return Ok(conj(c, a.safe, a.value.word()?.clone()));
    }
    let outer = c.meeting.replace(vec![]);
    let a = eval(c, lib, condition, env);
    let met = c.meeting.take().unwrap_or_default();
    c.meeting = outer;
    let a = a?;
    let holds = conj(c, a.safe, a.value.word()?.clone());
    Ok(instances(c, lib, met, env)?.into_iter().fold(holds, |holds, given| implies(c, &given, holds)))
}

/// Evaluate this, and give what the clauses say about the elements that it reads. What comes after it may assume that.
/// The clauses hold for the whole function, but only here is it known which element this is, such as on one path.
fn reading(c: &mut Circuit, lib: &mut Library, e: &Expr, env: &mut Env) -> Result<(Outcome, Vec<Value>)> {
    if c.clauses.is_empty() {
        return Ok((eval(c, lib, e, env)?, vec![]));
    }
    let outer = c.meeting.replace(vec![]);
    let a = eval(c, lib, e, env);
    let met = c.meeting.take().unwrap_or_default();
    c.meeting = outer;
    if let Some(outer) = &mut c.meeting {
        for (of, at) in &met {
            if !outer.iter().any(|(o, a)| o == of && a.bits == at.bits) {
                outer.push((of.clone(), at.clone()));
            }
        }
    }
    let a = a?;
    Ok((a, instances(c, lib, met, env)?))
}

/// What the clauses about every element that hold here say about these elements.
fn instances(c: &mut Circuit, lib: &mut Library, met: Vec<(Vec<Option<usize>>, Value)>, env: &mut Env) -> Result<Vec<Value>> {
    let mut all = vec![];
    if met.is_empty() {
        return Ok(all);
    }
    let items = std::mem::replace(&mut c.items, met);
    let mut failed = None;
    // A clause that reads an element itself would otherwise ask for itself again, without end.
    let clauses = std::mem::take(&mut c.clauses);
    for (clause, known) in clauses.iter().rev() {
        // It speaks of the values that its names had there. If one of them is another by now, it says nothing here.
        let (then, since) = env.split_at(*known);
        if since.iter().any(|(slot, _)| then.iter().any(|(old, _)| old == slot)) {
            continue;
        }
        let before = c.used;
        let given = eval(c, lib, clause, env);
        if c.used > before {
            match given.and_then(|given| Ok(given.value.word()?.clone())) {
                Ok(given) => all.push(given),
                Err(why) => failed = Some(why),
            }
        }
    }
    c.items = items;
    c.clauses = clauses;
    failed.map_or(Ok(all), Err)
}

/// The precondition for the elements that the function reads. Whether it traps has to be known without assuming that it holds.
fn entry(c: &mut Circuit, lib: &mut Library, pre: &Expr, env: &mut Env) -> Result<Outcome> {
    let clauses = std::mem::take(&mut c.clauses);
    let found = eval(c, lib, pre, env);
    c.clauses = clauses;
    found
}

/// Find out which elements the function reads, for the conditions on every element in its clauses.
fn meet(c: &mut Circuit, lib: &mut Library, f: &Function, env: &mut Env) -> Result<()> {
    if !f.pre.as_ref().is_some_and(Expr::every) && !f.body.every() {
        return Ok(());
    }
    c.meeting = Some(vec![]);
    let read = eval(c, lib, &f.body, env);
    let found = c.meeting.take().unwrap_or_default();
    read?;
    ensure!(found.len() <= 64, "the function reads too many elements");
    c.items = found;
    c.clauses = f.pre.clone().filter(Expr::every).map(|pre| (Rc::new(pre), env.len())).into_iter().collect();
    Ok(())
}

/// One word of a parameter, or of an element at these indexes.
fn leaf(c: &mut Circuit, number: Option<usize>, w: u8, tag: bool, index: &[Value]) -> Result<Value> {
    let Some(i) = number else { return Ok(Value::new(UNREAD.into(), vec![OFF; w.into()])) };
    if index.is_empty() {
        let bits = if tag { c.tag(i as u16, w) } else { c.input(i as u16, w) };
        return Ok(Value::new(format!("x{i}"), bits));
    }
    let text = format!("(x{i} {})", index.iter().map(|v| v.text.as_str()).collect::<Vec<_>>().join(" "));
    let inner = text[1..text.len() - 1].to_owned();
    let bits = c.read(i, index.iter().map(|v| v.bits.clone()).collect(), |c| closed(c, inner), w, tag)?;
    Ok(Value::new(text, bits))
}

/// The value of a parameter or an element, over the words that the theorem has.
fn build(c: &mut Circuit, ty: &Ty, numbers: &mut &[Option<usize>], index: &[Value]) -> Result<Tree> {
    let mut next = || {
        let (first, rest) = numbers.split_first()?;
        *numbers = rest;
        *first
    };
    Ok(match ty {
        Ty::Word(w) => Tree::Word(leaf(c, next(), *w, false, index)?),
        Ty::Enum(e) => {
            let raw = leaf(c, next(), 8, true, index)?;
            let last = Value::lit(8, e.variants.len() as u64 - 1);
            let tag = if raw.text == UNREAD || e.variants.len() == 256 {
                raw
            } else {
                let fits = cmp(c, &raw, &last, false);
                choose(c, &fits, &raw, &last)
            };
            let mut parts = vec![Tree::Word(tag)];
            for t in ty.parts().iter().skip(1) {
                parts.push(build(c, t, numbers, index)?);
            }
            Tree::Parts(parts)
        }
        Ty::Seq(t) => {
            let (own, rest) = numbers.split_at(1 + count(t));
            *numbers = rest;
            Tree::Seq { element: t.clone(), numbers: own.to_vec(), index: index.to_vec() }
        }
        Ty::Array(t, n) => {
            let (own, rest) = numbers.split_at(count(t));
            *numbers = rest;
            // No word stands for the length.
            let numbers = std::iter::once(None).chain(own.iter().copied()).collect();
            Tree::Sized(Box::new(Tree::Seq { element: t.clone(), numbers, index: index.to_vec() }), Value::lit(64, *n))
        }
        _ => Tree::Parts(ty.parts().iter().map(|t| build(c, t, numbers, index)).collect::<Result<_>>()?),
    })
}

impl Tree {
    fn length(&self, c: &mut Circuit) -> Result<Value> {
        let (numbers, index) = match self {
            Tree::Seq { numbers, index, .. } => (numbers, index),
            Tree::Fill(n, _) | Tree::Sized(_, n) => return Ok(n.clone()),
            Tree::Put(s, ..) => return s.length(c),
            Tree::Either(t, a, b) => {
                let (a, b) = (a.length(c)?, b.length(c)?);
                return Ok(if a.is(&b) { a } else { choose(c, t, &a, &b) });
            }
            _ => bail!("expected a sequence"),
        };
        let raw = leaf(c, numbers[0], 64, false, index)?;
        if raw.text == UNREAD {
            return Ok(raw);
        }
        Ok(operation(c, "&", &raw, &Value::lit(64, LONGEST))?.value)
    }

    fn inside(&self, c: &mut Circuit, at: &Value) -> Result<Value> {
        let len = self.length(c)?;
        let known = matches!((*at.origin, *len.origin), (Some(at), Some(len)) if at < len);
        Ok(if known { Value::yes() } else { cmp(c, at, &len, false) })
    }

    fn item(&self, c: &mut Circuit, at: &Value) -> Result<Tree> {
        Ok(match self {
            Tree::Seq { element, numbers, index } => {
                if index.is_empty() {
                    c.met(numbers, at);
                }
                let mut index = index.clone();
                index.push(at.clone());
                build(c, element, &mut &numbers[1..], &index)?
            }
            Tree::Fill(_, x) => (**x).clone(),
            Tree::Sized(s, _) => s.item(c, at)?,
            Tree::Put(s, i, x) => {
                if at.is(i) {
                    return Ok((**x).clone());
                }
                let other = s.item(c, at)?;
                if at.origin.is_some() && i.origin.is_some() {
                    return Ok(other);
                }
                let here = operation(c, "==", at, i)?.value;
                Tree::choose(c, &here, x, &other)?
            }
            Tree::Either(t, a, b) => {
                let (a, b) = (a.item(c, at)?, b.item(c, at)?);
                Tree::choose(c, t, &a, &b)?
            }
            _ => bail!("expected a sequence"),
        })
    }
}

/// The parameters of a function, over the words with these numbers.
fn parameters(c: &mut Circuit, f: &Function, numbers: &[Option<usize>]) -> Result<Env> {
    let mut rest = numbers;
    f.params.iter().zip(&f.slots).map(|((_, ty), slot)| Ok((*slot, build(c, ty, &mut rest, &[])?))).collect()
}

/// Which words of the parameters the function or its contract reads. A theorem holds for any value of the others.
fn reads(f: &Function, all: &[Input]) -> Result<Vec<bool>> {
    let mut c = Circuit::default();
    let mut lib = Library::default();
    let mut env = parameters(&mut c, f, &(0..all.len()).map(Some).collect::<Vec<_>>())?;
    meet(&mut c, &mut lib, f, &mut env)?;
    let mut texts = vec![];
    let mut note = |r: &Outcome| {
        texts.push(r.safe.text.clone());
        texts.extend(r.value.words().iter().map(|v| v.text.clone()));
    };
    if let Some(pre) = &f.pre {
        note(&entry(&mut c, &mut lib, pre, &mut env)?);
    }
    let result = eval(&mut c, &mut lib, &f.body, &mut env)?;
    note(&result);
    if let Some(post) = &f.post {
        env.push((f.out, result.value.change_words(&mut |v| Value { text: "result".into(), ..v })));
        note(&eval(&mut c, &mut lib, post, &mut env)?);
    }
    Ok((0..all.len()).map(|i| texts.iter().any(|t| names(t, &format!("x{i}")))).collect())
}

#[derive(Debug)]
struct Weak {
    turns: bool,
}

impl std::fmt::Display for Weak {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let why = if self.turns {
            "Box found no invariant of the loop that is strong enough"
        } else {
            "it fails for some result that Box leaves open, of the library or of an inner call"
        };
        f.write_str(why)
    }
}

impl std::error::Error for Weak {}

/// Whether every claim about a function with a loop is proved. Nothing if Box can't tell.
pub fn holds(f: &Function) -> Option<bool> {
    crate::circuit::quick(|| lower(f)).map_or(Some(false), |model| sure(&model))
}

pub fn proved(model: &Model) -> bool {
    model.claims.iter().all(|c| c.cert.as_ref().is_ok_and(|c| c.answer.is_ok()))
}

pub fn sure(model: &Model) -> Option<bool> {
    if model.unsure.is_some() {
        return None;
    }
    if model.claims.iter().any(|c| c.cert.as_ref().is_err_and(|e| e.is::<Weak>() || e.is::<crate::circuit::Wrong>())) {
        return Some(false);
    }
    model.claims.iter().all(|c| c.cert.is_ok()).then_some(true)
}

/// No input may lead to the state between two turns that a counterexample needs. So it refutes nothing.
fn settled(f: &Function, cert: Result<Certificate>) -> Result<Certificate> {
    let found = cert?;
    ensure!(f.replies.is_empty() || found.answer.is_ok(), "the model permits arbitrary service replies. A failing case leaves the caller open");
    ensure!(f.loops.is_empty() || found.answer.is_ok(), Weak { turns: f.loops.iter().any(|l| l.contains("before each turn")) });
    Ok(found)
}

pub fn lower(f: &Function) -> Result<Model> {
    lower_with(f, false)
}

/// What the function returns, word by word, as the clause sees it. A sequence counts with its length.
fn shown(c: &mut Circuit, tree: &Tree, all: &mut Vec<Vec<Id>>) -> Result<()> {
    match tree {
        Tree::Word(v) => all.push(v.bits.clone()),
        Tree::Parts(ts) => ts.iter().try_for_each(|t| shown(c, t, all))?,
        _ => all.push(tree.length(c)?.bits),
    }
    Ok(())
}

/// The names of those words. A `mut` parameter comes with the value that it has after the call.
fn returned_names(f: &Function) -> Vec<Input> {
    let mut all = vec![];
    match &f.body.ty {
        Ty::Tuple(parts) if !f.last.is_empty() => {
            inputs(&parts[0], "result".into(), &[], &mut all);
            for (name, ty) in f.last.iter().zip(&parts[1..]) {
                inputs(ty, format!("after {name}"), &[], &mut all);
            }
        }
        ty => inputs(ty, "result".into(), &[], &mut all),
    }
    all.retain(|i| i.depth == 0);
    all
}

/// With `returning` the model also has the claim that the clause holds if the function returns, whether it can trap or not.
pub fn lower_with(f: &Function, returning: bool) -> Result<Model> {
    // A proof for any product holds for this one. A counterexample may need another product than there is.
    if let Ok((model, products)) = lower_as(f, returning, true)
        && (products == 0 || crate::circuit::guessing() || proved(&model))
    {
        return Ok(model);
    }
    Ok(lower_as(f, returning, false)?.0)
}

/// Fail if no input meets the precondition. Give a note if Box can't tell, which only happens with a clause about every element.
fn admits(c: &Circuit, pre: &Eval, clause: &Expr, env: &mut Env, inputs: usize) -> Result<Option<String>> {
    // An example is often easy to find where the whole diagram is large.
    let look = |c: &mut Circuit, pre: &Eval| -> Result<Option<(Vec<u64>, Tables)>> {
        let live = c.and(pre.safe.wire(), pre.value.wire());
        let none = c.inv(live);
        if let Some(found) = c.example(none, inputs)? {
            return Ok(Some(found));
        }
        let shown = crate::circuit::seek(|| c.certify(none, inputs))?;
        Ok(shown.answer.err().map(|values| (values, shown.tables)))
    };
    let mut c = c.clone();
    if !clause.every() {
        ensure!(look(&mut c, pre)?.is_some(), "the precondition admits no input");
        return Ok(None);
    }
    let mut lib = Library::default();
    c.meeting = Some(vec![]);
    let read = eval(&mut c, &mut lib, clause, env);
    let mut items = c.meeting.take().unwrap_or_default();
    read?;
    let about = c.about.clone();
    let lit = |i: u64| about.iter().map(move |of| (of.clone(), Value::lit(64, i)));
    items.extend(lit(0));
    let mut state = |c: &mut Circuit, items: Vec<_>| -> Result<Eval> {
        c.items = items;
        let Outcome { value, safe } = eval(c, &mut lib, clause, env)?;
        Ok(Eval { value: value.word()?.clone(), safe })
    };
    // If all elements are the same, the clause holds for all if it holds for one.
    let now = state(&mut c, items.clone())?;
    let live = c.and(now.safe.wire(), now.value.wire());
    let none = c.inv(live);
    if c.uniform(none)? {
        return Ok(None);
    }
    for _ in 0..8 {
        let now = state(&mut c, items.clone())?;
        // The clause holds for more elements than these, so if these admit no input, it doesn't either.
        let found = look(&mut c, &now);
        if found.as_ref().is_err_and(|e| e.is::<crate::circuit::Unrelated>()) {
            break;
        }
        let Some((values, tables)) = found? else { bail!("the precondition admits no input") };
        // All other elements of this example are zero, so one of them stands for the rest.
        let mut places = tables.keys().filter_map(|(_, at)| at.first().copied()).collect::<std::collections::BTreeSet<_>>();
        let other = (0..).find(|i| !places.contains(i)).unwrap_or_default();
        places.insert(other);
        if places.len() > 64 {
            break;
        }
        let all = places.iter().flat_map(|i| lit(*i)).collect::<Vec<_>>();
        let whole = state(&mut c, all.clone())?;
        let on = c.values(&values, &tables);
        if on[whole.safe.wire()] && on[whole.value.wire()] {
            return Ok(None);
        }
        items.extend(all);
    }
    Ok(Some("a clause about every element: Box found no input that meets it, and no proof that there is none. The kernels accept the proofs, but if there is no such input, they say nothing".into()))
}

/// Also give the number of large products.
fn lower_as(f: &Function, returning: bool, opaque: bool) -> Result<(Model, usize)> {
    f.pre.iter().try_for_each(Expr::clause)?;
    f.post.iter().try_for_each(|post| post.assumes(true))?;
    // With a loop or such a clause the body gives the truth of what has to be shown, and otherwise the result.
    f.body.assumes(!f.loops.is_empty())?;
    let mut all = vec![];
    for (name, ty) in &f.params {
        inputs(ty, name.clone(), &[], &mut all);
    }
    ensure!(all.len() < 1 << 12, "too many words in the parameters");
    // Plain parameters all stay, so that a specification in AnTT can name them.
    let kept = if f.args.len() == f.params.len() { vec![true; all.len()] } else { reads(f, &all)? };
    let mut c = Circuit::default();
    let mut lib = Library::default();
    let mut live = vec![];
    let mut numbers = vec![];
    for (input, kept) in all.into_iter().zip(kept) {
        numbers.push(kept.then_some(live.len()));
        if kept {
            ensure!(live.len() < 256, "the function reads too many words of its parameters");
            live.push(input);
        }
    }
    let mut env = parameters(&mut c, f, &numbers)?;
    let (slots, n) = (env.len(), live.len());
    let bit = |r: Outcome| -> Result<Eval> { Ok(Eval { value: r.value.word()?.clone(), safe: r.safe }) };
    let mut unsure = None;
    let pre = if let Some(p) = &f.pre { bit(eval(&mut c, &mut lib, p, &mut env)?)? } else { Eval::pure(Value::yes()) };
    // Don't offer an apparently green guarantee to a caller who cannot exist. The last model is no guess, so it gets asked.
    if let Some(clause) = &f.pre
        && !crate::circuit::guessing()
    {
        unsure = admits(&c, &pre, clause, &mut env, n)?;
    }
    // Whether the precondition admits an input depends on each product in it.
    c.opaque = opaque;
    meet(&mut c, &mut lib, f, &mut env)?;
    let pre = if f.pre.as_ref().is_some_and(Expr::every) { bit(entry(&mut c, &mut lib, f.pre.as_ref().unwrap(), &mut env)?)? } else { pre };
    let result = eval(&mut c, &mut lib, &f.body, &mut env)?;
    let mut given = vec![];
    if returning {
        shown(&mut c, &result.value, &mut given)?;
    }
    let name = &f.name;
    let params = (0..n).map(|i| format!(" x{i}")).collect::<String>();
    let typed =
        live.iter().enumerate().map(|(i, input)| format!(" (x{i} : {}W.{})", "W.W64 → ".repeat(input.depth), word::ty(input.width))).collect::<String>();
    let quant = if n == 0 { String::new() } else { format!("{} → ", typed.trim()) };
    let mut code = String::from("use boxproof.Word as W\n");
    let mut output = |key: &str, w: u8, expr: &str| {
        writeln!(code, "\nabbrev pub {key}_{name} : {quant}W.{}\n{key}_{name}{params} = {expr}", word::ty(w)).unwrap();
    };
    let single = matches!(result.value, Tree::Word(_));
    let mut at = 0;
    let returned = result.value.change_words(&mut |v| {
        let key = if single { "value".to_owned() } else { format!("value{at}") };
        at += 1;
        output(&key, v.width(), &v.text);
        Value { text: format!("({key}_{name}{params})"), ..v }
    });
    if f.pre.is_some() {
        output("admitted", 1, &pre.value.text);
    }
    env.push((f.out, returned));
    // Several clauses are taken one by one, as Blood checks them: a later one runs only where the earlier ones hold.
    // What each gives is kept, so that a counterexample can name the clause that it breaks.
    let mut parts = vec![];
    let post = if f.clauses.len() > 1 && f.loops.is_empty() {
        let mut all: Option<Eval> = None;
        for (words, one) in &f.clauses {
            let one = bit(eval(&mut c, &mut lib, one, &mut env)?)?;
            parts.push((words.clone(), one.value.wire()));
            all = Some(match all {
                None => one,
                Some(Eval { value, safe }) => {
                    let then = implies(&mut c, &value, one.safe);
                    Eval { value: conj(&mut c, value, one.value), safe: conj(&mut c, safe, then) }
                }
            });
        }
        all.context("a clause")?
    } else if let Some(p) = &f.post {
        bit(eval(&mut c, &mut lib, p, &mut env)?)?
    } else {
        Eval::pure(Value::yes())
    };
    let (mut broken, mut first_false) = (None, None);
    let clause = post.value;
    let total = whole(&mut c, &pre, result.safe.clone(), post.safe);
    let mut claims = vec![];
    let mut goals = String::from("use boxproof.Word as W\nuse boxproof.Code\n");
    let mut claim = |key: &str, text: String, v: &Value, cert: Result<Certificate>| {
        let id = format!("{key}_{name}");
        output(key, 1, &v.text);
        writeln!(goals, "\nabbrev pub Goal_{id} : Type 0\nGoal_{id} = {quant}W.Same (Code.{id}{params}) W.on").unwrap();
        if let Ok(Certificate { answer: Err(values), tables, .. }) = &cert {
            let witnesses = live.iter().enumerate().map(|(i, input)| format!(" ({})", qualify(&input.witness(i, values[i], tables)))).collect::<String>();
            writeln!(goals, "\nabbrev pub Goal_counter_{id} : Type 0\nGoal_counter_{id} = W.Same (Code.{id}{witnesses}) W.off").unwrap();
        }
        claims.push(Claim { id, text, cert, results: None, returned: vec![], broken: None });
    };
    let safe = c.certify(total.wire(), n).or_else(|why| {
        if why.is::<crate::circuit::Wrong>() {
            return Err(why);
        }
        // A large product can exhaust the diagram even when many inputs
        // overflow. Try a concrete witness only on the exact circuit.
        // As for any counterexample both kernels must check the closed term.
        if !opaque
            && c.products > 0
            && f.loops.is_empty()
            && !crate::circuit::guessing()
            && let Ok(Some((inputs, tables))) = c.example(total.wire(), n)
        {
            return Ok(Certificate { answer: Err(inputs), tables, nodes: 0, steps: 0 });
        }
        // Without a clause or a loop nothing depends on the path, so one would be no smaller.
        let none = Expr::truth(true);
        let post = match &f.post {
            Some(post) => post,
            None if !f.loops.is_empty() => &none,
            None => return c.certify_path(total.wire(), n).map_err(|_| why),
        };
        let paths = Paths { post, pre: &pre, safe: None, inputs: n, leaves: 0, slots, out: f.out, deep: false, single: false, bare: false };
        paths.run(&mut c, &mut lib, &f.body, &env).or_else(|e| if f.loops.is_empty() { c.certify_path(total.wire(), n) } else { Err(e) }).map_err(|_| why)
    });
    let safe = settled(f, safe);
    let shown = safe.as_ref().is_ok_and(|s| s.answer.is_ok());
    claim(
        "safe",
        format!(
            "entry is defined and admitted inputs cause no arithmetic or shift trap{}, including in the exit predicate{}",
            if f.loops.is_empty() { "" } else { " at any turn of a loop or depth of a call" },
            if f.obliged { ", and meet the contract of each called function" } else { "" }
        ),
        &total,
        safe,
    );
    if f.post.is_some() {
        let holds = implies(&mut c, &pre.value, clause.clone());
        let ok = conj(&mut c, Value::bit(format!("(safe_{name}{params})"), total.wire()), holds);
        let cert = if let (Kind::If(test, left, right), true) = (&f.body.kind, single) {
            env.truncate(slots);
            let condition = bit(eval(&mut c, &mut lib, test, &mut env)?)?.value;
            let a = bit(eval(&mut c, &mut lib, left, &mut env)?)?.value;
            let b = bit(eval(&mut c, &mut lib, right, &mut env)?)?.value;
            env.push((f.out, Tree::Word(Value::yes())));
            let mut on_path = |branch: &Value, yes: bool| -> Result<Certificate> {
                env[slots].1 = Tree::Word(branch.clone());
                let asserted = bit(eval(&mut c, &mut lib, f.post.as_ref().unwrap(), &mut env)?)?.value;
                let holds = implies(&mut c, &pre.value, asserted);
                let formula = c.and(total.wire(), holds.wire());
                let goal = if yes { c.sel(condition.wire(), ON, formula) } else { c.sel(condition.wire(), formula, ON) };
                c.certify(goal, n)
            };
            let when_true = on_path(&a, true);
            let when_false = on_path(&b, false);
            match (when_true, when_false) {
                (Ok(p), Ok(q)) => {
                    let (answer, tables) = match (p.answer, q.answer) {
                        (Ok(t), Ok(e)) => {
                            let selected = format!("(W.choose{} choice {} {})", f.ret, a.text, b.text);
                            let pred = ok
                                .text
                                .replace(&format!("(value_{name}{params})"), &selected)
                                .replace(&format!("(safe_{name}{params})"), &format!("(Code.safe_{name}{params})"));
                            let body = format!("  Word.byTest {} (λ choice. {pred})\n    (\n{t})\n    (\n{e})", condition.text);
                            (Ok(body.replace("W.", "Word.")), Tables::new())
                        }
                        (Err(v), _) => (Err(v), p.tables),
                        (_, Err(v)) => (Err(v), q.tables),
                    };
                    Ok(Certificate { nodes: p.nodes + q.nodes, steps: p.steps + q.steps, answer, tables })
                }
                _ => c.certify(ok.wire(), n),
            }
        } else {
            c.certify(ok.wire(), n)
        };
        let cert = cert.or_else(|whole| {
            if whole.is::<crate::circuit::Wrong>() {
                return Err(whole);
            }
            let wire = if shown { c.known(format!("checked_safe_{name}{params}")) } else { total.wire() };
            let safe = Some(Value::bit(format!("(Code.safe_{name}{params})"), wire));
            let paths =
                Paths { post: f.post.as_ref().unwrap(), pre: &pre, safe, inputs: n, leaves: 0, slots, out: f.out, deep: false, single: false, bare: false };
            paths.run(&mut c, &mut lib, &f.body, &env).or_else(|e| if f.loops.is_empty() { c.certify_path(ok.wire(), n) } else { Err(e) }).map_err(|_| whole)
        });
        let text = if f.loops.is_empty() { format!("returns and satisfies {}", f.ensures) } else { format!("satisfies {} whenever it returns", f.ensures) };
        let cert = settled(f, cert);
        // Blood stops at the first clause that is false. Where the function traps there, no clause is to blame.
        if let Ok(Certificate { answer: Err(values), tables, .. }) = &cert {
            let bits = c.values(values, tables);
            if bits[total.wire()] && bits[pre.value.wire()] && !bits[clause.wire()] {
                first_false = if parts.is_empty() { Some(0) } else { parts.iter().position(|(_, wire)| !bits[*wire]) };
                // The report already names a single clause in the question.
                broken = first_false.and_then(|at| parts.get(at)).map(|(words, _)| words.clone());
            }
        }
        claim("post", text, &ok, cert);
    }
    // In a loop, safety stands for more than traps: a turn may break an invariant. So this form is not for loops.
    if let (true, Some(_), true) = (returning, &f.post, f.loops.is_empty()) {
        let holds = implies(&mut c, &pre.value, clause);
        let runs = Value::bit(format!("(safe_{name}{params})"), total.wire());
        let ok = implies(&mut c, &runs, holds);
        let cert = c.certify(ok.wire(), n);
        let mut returned = vec![];
        if let Ok(Certificate { answer: Err(values), tables, .. }) = &cert {
            let bits = c.values(values, tables);
            let words = given.iter().map(|w| w.iter().enumerate().fold(0, |n, (i, id)| n | (u64::from(bits[*id]) << i))).collect::<Vec<_>>();
            let names = returned_names(f);
            ensure!(names.len() == words.len(), "the result has another shape than its type");
            returned = describe(&names, &words, &Tables::new());
            if returned.is_empty() {
                returned.push(("result".into(), "()".into()));
            }
        }
        claim("returned", format!("{RETURNING}{}", f.ensures), &ok, cert);
        claims.last_mut().context("a claim")?.returned = returned;
    }
    if let Some(claim) = claims.iter_mut().find(|claim| claim.id == format!("post_{name}")) {
        claim.broken = broken;
    }
    ensure!(!code.contains(UNREAD) && code.len() < 4 * TOO_LONG, "the model is incomplete or too large");
    Ok((
        Model { first_false, library: lib.text(), code, goals, claims, params, quant, spec: None, proof: None, foreign: None, extra: "", unsure, inputs: live },
        c.products,
    ))
}

fn describe(inputs: &[Input], values: &[u64], tables: &Tables) -> Vec<(String, String)> {
    let mut all: Vec<(&Input, &[u64], u64)> = vec![];
    for (i, input) in inputs.iter().enumerate() {
        if input.depth == 0 {
            all.push((input, &[], values[i]));
        }
        all.extend(
            tables
                .range((i, vec![])..(i + 1, vec![]))
                .filter(|((_, index), _)| input.sizes.iter().all(|(depth, n)| index[*depth] < *n))
                .map(|((_, index), v)| (input, index.as_slice(), *v)),
        );
    }
    let tags = all.iter().filter(|(i, ..)| !i.variants.is_empty());
    let chosen = tags.map(|(i, index, v)| (Input::at(&i.name, index), i.variant(*v))).collect::<Vec<_>>();
    // Leave out the fields of variants that this input doesn't have.
    let shown =
        all.iter().filter(|(input, index, _)| !input.within.iter().any(|(tag, i)| chosen.iter().any(|(name, v)| *name == Input::at(tag, index) && v != i)));
    let named = shown.map(|(input, index, v)| (Input::at(&input.name, index), input.show(*v))).collect::<Vec<_>>();
    // An element beyond the length is only there for the theorem.
    let beyond = |name: &str| {
        name.match_indices('[').any(|(at, _)| {
            let index = name[at + 1..].split(']').next().and_then(|i| i.parse::<u64>().ok());
            let length = format!("{}.len()", &name[..at]);
            named.iter().any(|(n, v)| *n == length && v.parse::<u64>().ok() <= index)
        })
    };
    named.iter().filter(|(name, _)| !beyond(name)).cloned().collect()
}

impl Model {
    /// The parts of an input that a counterexample needs, by the names that a person can read.
    pub fn describe(&self, values: &[u64], tables: &Tables) -> Vec<(String, String)> {
        describe(&self.inputs, values, tables)
    }

    pub fn lib(&self) -> String {
        let mut s = String::from("pub mod Word\npub mod Code\n");
        if self.foreign.is_some() {
            s.push_str("pub mod CppWord\npub mod Cpp\n");
        }
        if self.spec.is_some() {
            s.push_str("pub mod Spec\n");
        }
        s.push_str("pub mod Goals\n");
        if self.proof.is_some() {
            s.push_str("pub mod Proof\n");
        }
        s.push_str("from boxproof.Word use off, on, same, ident, sel, merge, branch, split, agree, progress\n");
        for claim in &self.claims {
            let id = &claim.id;
            if let Ok(Certificate { answer: Err(_), .. }) = &claim.cert {
                // An equality states both results, their difference, that the function returns, and any precondition.
                let term = match (claim.results.is_some(), self.extra.is_empty()) {
                    (false, _) => "same",
                    (true, true) => "(same, same, same, same)",
                    (true, false) => "(same, same, same, same, same)",
                };
                writeln!(s, "\nchecked_counter_{id} : Goals.Goal_counter_{id}\nchecked_counter_{id} = {term}").unwrap();
            } else if let Ok(Certificate { answer: Ok(term), .. }) = &claim.cert {
                writeln!(
                    s,
                    "\nchecked_{id} : Goals.Goal_{id}\nchecked_{id}{}{} =\n{term}",
                    self.params,
                    if id.starts_with("exact_") { self.extra } else { "" }
                )
                .unwrap();
            }
        }
        s
    }
}

#[cfg(test)]
#[path = "../tests/negative/models.rs"]
mod negative;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blood::parse;

    #[test]
    fn variable_shifts_use_every_count_bit() {
        let mut lib = Library::default();
        for width in [8u8, 16, 32, 64] {
            let mask = u64::MAX >> (64 - width);
            let input = 0x935a_c7b1_9568_3fa5 & mask;
            let x = Value::lit(width, input);
            for count_width in [8, 16, 32, 64].into_iter().filter(|&w| w <= width) {
                let high = 1u64 << (count_width - 1);
                for count in (0..=u64::from(width)).chain([high, high + 1]) {
                    let n = Value::lit(count_width, count);
                    for left in [false, true] {
                        // Feed constant wires through the non-literal path so the
                        // expected result can use just native integer operations.
                        let got = shift(&mut Circuit::default(), &mut lib, &x, &n, left, &Kind::Var(0));
                        let valid = count < u64::from(width);
                        let expected = if !valid {
                            0
                        } else if left {
                            (input << count) & mask
                        } else {
                            input >> count
                        };
                        assert_eq!(got.safe.wire(), usize::from(valid));
                        assert_eq!(got.value.bits, Value::lit(width, expected).bits, "u{width}, u{count_width}, count={count}, left={left}");
                    }
                }
            }
        }
    }

    #[test]
    fn shift_count_precedes_output_bit() {
        // Compare each model with an independent literal. Using another
        // shift in the postcondition could hide a swapped argument.
        for (input, op, count, expected) in [(5, "<<", 2, 20), (5, ">>", 2, 1), (129, "<<", 1, 2), (128, ">>", 7, 1), (1, "<<", 7, 128)] {
            let text = format!("fn f(x:u8)->u8 requires x == {input} ensures {{ y => y == {expected} }} {{ x {op} {count} }}");
            let model = lower(&parse("f", &text).unwrap()).unwrap();
            assert_eq!(model.claims.len(), 2);
            for claim in model.claims {
                assert!(claim.cert.unwrap().answer.is_ok(), "{text}: {}", claim.id);
            }
        }
    }

    #[test]
    fn packed() {
        let f = parse(
            "pair",
            "pub fn pair(a:u32, b:u32)->u64 ensures { key => (key>>32)==a.to_u64() && (key & 0xffff_ffff)==b.to_u64() } { (a.to_u64()<<32) | b.to_u64() }",
        )
        .unwrap();
        let m = lower(&f).unwrap();
        assert_eq!(m.claims.len(), 2);
        for claim in &m.claims {
            let cert = claim.cert.as_ref().unwrap();
            assert!(cert.answer.is_ok());
        }
        assert!(m.lib().contains("checked_post_pair : Goals.Goal_post_pair"));
    }
}
#[test]
fn larger_widths() {
    for bits in [8, 16, 32, 64] {
        for (key, expr) in [
            ("inc", format!("(x:u{bits}) -> u{bits} requires x < {} ensures {{ r => r > x }} {{ x + 1 }}", u64::MAX >> (64 - bits))),
            ("min", format!("(a:u{bits},b:u{bits}) -> u{bits} ensures {{ v => (v == a || v == b) && v <= a && v <= b }} {{ if a < b {{ a }} else {{ b }} }}")),
            ("prev", format!("(x:u{bits})->bool ensures {{ b => b == (x != 0) }} {{ x != 0 && x - 1 < x }}")),
            ("mask", format!("(x:u{bits},y:u{bits}) -> bool ensures {{ok=>ok == ((y & x)==y)}} {{ (x & y)==y }}")),
        ] {
            let f = crate::blood::parse("f", &format!("fn f{expr}")).unwrap();
            let m = lower(&f).unwrap();
            for claim in m.claims {
                assert!(claim.cert.is_ok_and(|c| c.answer.is_ok()), "{key}/{bits} {}", claim.id);
            }
        }
    }
}
/// Blood takes several `requires` and several `ensures` on a function, in any order. It checks each kind in the order of
/// the text and stops at the first clause that is false.
#[test]
fn several_clauses_count_together() {
    let read = |s: &str| crate::blood::parse("f", &format!("pub fn f{s}")).unwrap_or_else(|e| panic!("{s}: {e:#}"));
    let check = |s: &str| lower(&read(s)).unwrap().claims.into_iter().map(|c| c.cert.unwrap().answer.err()).collect::<Vec<_>>();
    // The clause of the result that a counterexample breaks, if Box names one.
    let broken = |s: &str| lower(&read(s)).unwrap().claims.into_iter().find(|c| c.id == "post_f").unwrap().broken;
    let larger = "{ if a < b { b } else { a } }";
    // Each `ensures` names the result as it likes.
    assert_eq!(check(&format!("(a:u8,b:u8)->u8 ensures {{ r => r >= a }} ensures {{ s => s >= b }} {larger}")), vec![None, None]);
    // One wrong clause is enough, whether it stands last or first. Safety is proved all the same, and the clause is named.
    for (wrong, which) in [
        ("ensures { r => r >= a } ensures { s => s > b }", "ensures { s => s > b }"),
        ("ensures { r => r > a } ensures { s => s >= b }", "ensures { r => r > a }"),
        ("ensures { r => r >= a } ensures { s => s > b } ensures { t => t == a || t == b }", "ensures { s => s > b }"),
    ] {
        let text = format!("(a:u8,b:u8)->u8 {wrong} {larger}");
        let found = check(&text);
        assert!(found[0].is_none() && found[1].is_some(), "{wrong}: {found:?}");
        assert_eq!(broken(&text).as_deref(), Some(which));
    }
    // Where both are wrong for some input, the one that Blood would stop at is the first that is false there.
    let both = broken(&format!("(a:u8,b:u8)->u8 ensures {{ r => r > a }} ensures {{ s => s > b }} {larger}"));
    assert!(matches!(both.as_deref(), Some("ensures { r => r > a }" | "ensures { s => s > b }")), "{both:?}");
    // An input that traps breaks no clause, so none is named. Nor is one named where there is only one.
    let sum = "(a:u8,b:u8)->u8 ensures { r => r >= a } ensures { r => r >= b } { a + b }";
    assert!(check(sum).iter().all(Option::is_some));
    assert_eq!(broken(sum), None);
    let one = format!("(a:u8,b:u8)->u8 ensures {{ s => s > b }} {larger}");
    assert!(check(&one)[1].is_some() && broken(&one).is_none() && read(&one).clauses.is_empty());
    // The sum is safe only under both conditions.
    assert_eq!(check("(a:u8,b:u8)->u8 requires a < 100 requires b < 100 { a + b }"), vec![None]);
    assert!(check("(a:u8,b:u8)->u8 requires a < 100 { a + b }")[0].is_some());
    assert!(check("(a:u8,b:u8)->u8 requires b < 100 { a + b }")[0].is_some());
    // A second condition that no input meets admits nothing, and Box doesn't call that proved.
    assert!(lower(&read("(a:u8)->u8 requires a < 9 requires a > 9 { a }")).is_err());
    // A later clause runs only where the earlier ones hold, so its sum can't trap. The other way round it can.
    assert_eq!(check("(a:u8,b:u8)->u8 requires a < 200 requires a + 50 > b { a }"), vec![None]);
    assert!(check("(a:u8,b:u8)->u8 requires a + 50 > b requires a < 200 { a }")[0].is_some());
    // The same for the clauses of the result. Where the first is false Blood stops, so the sum of the second can't trap.
    let late = "(a:u8)->u8 ensures { r => r < 100 } ensures { r => r + 100 > a } { a }";
    let found = check(late);
    assert!(found[0].is_none() && found[1].is_some(), "{found:?}");
    assert_eq!(broken(late).as_deref(), Some("ensures { r => r < 100 }"));
    assert!(check("(a:u8)->u8 ensures { r => r + 100 > a } ensures { r => r < 100 } { a }")[0].is_some());
    // Three of each. The report has the words of all of them.
    let three = "requires a < 50 requires b < 50 requires c < 50 ensures { r => r >= a } ensures { r => r >= b } ensures { t => t < 150 }";
    let text = format!("(a:u8,b:u8,c:u8)->u8 {three} {{ a + b + c }}");
    assert_eq!(check(&text), vec![None, None]);
    let f = read(&text);
    assert_eq!(f.requires, ["requires a < 50", "requires b < 50", "requires c < 50"]);
    assert_eq!(f.ensures, "ensures { r => r >= a } ensures { r => r >= b } ensures { t => t < 150 }");
    assert_eq!(
        f.clauses.iter().map(|(words, _)| words.as_str()).collect::<Vec<_>>(),
        ["ensures { r => r >= a }", "ensures { r => r >= b }", "ensures { t => t < 150 }"]
    );
    // Blood takes the two kinds in any order, and the meaning is the same.
    assert_eq!(check("(a:u8)->u8 ensures { r => r == a + 1 } requires a < 9 { a + 1 }"), vec![None, None]);
    let mixed = "(a:u8,b:u8)->u8 requires a < 100 ensures { r => r >= a } requires b < 100 ensures { r => r >= b } { a + b }";
    assert_eq!(check(mixed), vec![None, None]);
    let f = read(mixed);
    assert_eq!((f.requires.join(", ").as_str(), f.ensures.as_str()), ("requires a < 100, requires b < 100", "ensures { r => r >= a } ensures { r => r >= b }"));
    assert!(check("(a:u8,b:u8)->u8 ensures { r => r >= a } requires b < 100 ensures { r => r >= b } { a + b }")[0].is_some());
}

#[test]
fn traps_casts_and_caller_conditions() {
    let check = |s: &str| {
        let f = crate::blood::parse("f", &format!("pub fn f{s}")).unwrap();
        lower(&f).unwrap().claims.into_iter().map(|c| c.cert.unwrap().answer.err()).collect::<Vec<_>>()
    };
    assert_eq!(check("(x:u8)->u8 { x+1 }"), vec![Some(vec![255])]);
    assert_eq!(check("(x:u8)->u8 { x-1 }"), vec![Some(vec![0])]);
    assert_eq!(check("(x:u8)->u8 requires x<255 ensures {y=>y>x} {x+1}"), vec![None, None]);
    assert_eq!(check("(x:u8)->u8 {let y=x+1 x}"), vec![Some(vec![255])]);
    assert_eq!(check("(x:u8)->u8 { x<<8 }"), vec![Some(vec![0])]);
    assert_eq!(check("(x:u8,n:u8)->u8 { x<<n }"), vec![Some(vec![0, 8])]);
    assert_eq!(check("(x:u32,n:u8)->u32 { if n < 32 { x>>n } else { 0 } }"), vec![None]);
    assert_eq!(check("(n:u8)->u8 requires n<8 ensures {y=>(y>>n)==1} { 1u8<<n }"), vec![None, None]);
    assert!(crate::blood::parse("f", "fn f(x:u8,n:u16)->u8 { x>>n }").is_err());
    assert!(crate::blood::parse("f", "fn f(x:u8,n:bool)->u8 { x<<n }").is_err());
    assert_eq!(check("(x:u8)->u8 {if x>0 {x-1} else {0}}"), vec![None]);
    assert_eq!(check("(x:u8)->bool { x==255 || x+1>0 }"), vec![None]);
    assert_eq!(check("(x:u8)->bool { x!=255 && x+1>0 }"), vec![None]);
    assert_eq!(check("(x:u8)->bool { x==255 && x+1>0 }"), vec![Some(vec![255])]);
    assert_eq!(check("(x:u8)->u8 requires x + 1 > x { x }"), vec![Some(vec![255])]);
    assert_eq!(check("(x:u32)->u32 ensures { v => v == (x & 255) } { x.to_u8().to_u32() }"), vec![None, None]);
    assert_eq!(check("(b:bool)->u32 { if b {1} else {0} }"), vec![None]);
    assert!(lower(&crate::blood::parse("f", "fn f(x:u8)->u8 requires x < 0 {x}").unwrap()).is_err());
}
#[test]
fn products_calls_and_statements() {
    let known = [
        ("SIZE", "const SIZE: u8 = 1 << 4"),
        ("twice", "fn twice(x: u8) -> u8 requires x < 128 ensures { r => r >= x } { x * 2 }"),
        ("odd", "fn odd(x: u8) -> u8 ensures { r => r > x } { x | 1 }"),
    ];
    let known = known.iter().map(|(n, t)| (n.to_string(), Ok(t.to_string()))).collect();
    let check = |s: &str| {
        let f = crate::blood::read("f", &format!("fn f{s}"), &known).unwrap();
        lower(&f).unwrap().claims.into_iter().map(|c| c.cert.unwrap().answer.err()).collect::<Vec<_>>()
    };
    assert_eq!(check("(x:u8)->u8 { x * 2 }"), vec![Some(vec![128])]);
    assert_eq!(check("(x:u8)->u8 requires x <= 85 ensures { r => r == x + x + x } { 3 * x }"), vec![None, None]);
    assert_eq!(check("(x:u8)->u8 requires x <= 86 { x * 3 }"), vec![Some(vec![86])]);
    assert_eq!(check("(x:u8)->u8 ensures { r => r == 0 } { x * 0 }"), vec![None, None]);
    assert_eq!(check("(x:u32)->u32 requires x < 1000 { x * 116343 }"), vec![None]);
    assert_eq!(check("(x:u32)->u64 { x.to_u64() * 1000000 }"), vec![None]);
    assert_eq!(check("(x:u32)->u32 ensures { r => r & 1 == x & 1 } { x.wrapping_mul(0x9e37_79b1) }"), vec![None, None]);
    assert_eq!(check("(x:u8)->u8 ensures { r => r < SIZE } { x % SIZE }"), vec![None, None]);
    // A callee's contract is an obligation of the caller.
    assert_eq!(check("(x:u8)->u8 { twice(x) }"), vec![Some(vec![128])]);
    assert_eq!(check("(x:u8)->u8 requires x < 128 { twice(x) }"), vec![None]);
    assert_eq!(check("(x:u8)->u8 { if x >= 128 { return 0 } twice(x) }"), vec![None]);
    assert_eq!(check("(x:u8)->u8 { odd(x) }"), vec![Some(vec![1])]);
    assert_eq!(check("(x:u8)->u8 ensures { r => r <= 9 } { let n = x if n > 9 { n = 9 } n }"), vec![None, None]);
}

/// The circuit agrees with the integers of Rust, for values and for traps.
#[test]
fn signed_products_match_i128() {
    let cases = [
        i64::MIN,
        i64::MIN + 1,
        -(1 << 62),
        -4294967296,
        -3037000500,
        -2147483649,
        -2147483648,
        -7,
        -2,
        -1,
        0,
        1,
        2,
        7,
        2147483647,
        2147483648,
        3037000499,
        3037000500,
        4294967296,
        1 << 62,
        i64::MAX,
    ];
    let check = |body: &str, factors: &[i64]| {
        let source = format!("fn f(a:i64, b:i64) -> i64 {{ {body} }}");
        let f = crate::blood::read("f", &source, &crate::blood::Known::new()).unwrap();
        let mut c = Circuit::default();
        let mut env = parameters(&mut c, &f, &[Some(0), Some(1)]).unwrap();
        let result = eval(&mut c, &mut Library::default(), &f.body, &mut env).unwrap();
        let bits = &result.value.words()[0].bits;
        for a in cases {
            for &b in factors {
                let exact = i128::from(a) * i128::from(b);
                let values = c.values(&[a as u64, b as u64], &Tables::new());
                assert_eq!(values[result.safe.wire()], i64::try_from(exact).is_ok(), "{body} at {a}, {b}");
                if values[result.safe.wire()] {
                    let value = bits.iter().enumerate().fold(0, |n, (i, id)| n | (u64::from(values[*id]) << i));
                    assert_eq!(value as i64, exact as i64, "{body} at {a}, {b}");
                }
            }
        }
    };
    check("a * b", &cases);
    for n in cases {
        check(&format!("{n} * a"), &[n]);
        check(&format!("a * {n}"), &[n]);
    }
}

#[test]
fn products_match_integers() {
    let mut lib = Library::default();
    for width in [8u8, 16, 32, 64] {
        let mask = u64::MAX >> (64 - width);
        let some = [0, 1, 2, 3, 61, 255, mask / 3, mask / 2, mask / 2 + 1, mask - 1, mask, 0x9e37_79b9_7f4a_7c15 & mask];
        for x in some {
            for y in some {
                let exact = u128::from(x) * u128::from(y);
                for wrapping in [false, true] {
                    for known in [None, Some(y)] {
                        let got = multiply(&mut Circuit::default(), &mut lib, &Value::lit(width, x), &Value::lit(width, y), known, wrapping);
                        assert_eq!(got.value.bits, Value::lit(width, exact as u64 & mask).bits, "u{width} {x} * {y}");
                        assert_eq!(got.safe.wire(), usize::from(wrapping || exact <= u128::from(mask)), "u{width} {x} * {y}");
                    }
                }
            }
        }
    }
}
#[test]
fn structs_tuples_and_enums() {
    let known = [
        ("Form", "@derive(Copy, Eq)\npub enum Form { Var, App(u32, u32), Note { a: u8, b: u16 = 3 }, One { only: u32 } }"),
        ("Row", "@derive(Copy, Eq)\npub struct Row { form: Form, first: u32, small: u8 = 7 }"),
        ("Bare", "@derive(Copy)\nstruct Bare { x: u8 }"),
        ("Heap", "pub struct Heap { cells: Vec<u32> = Vec.filled(4096, 0), name: str = \"\", top: u8, wide: [u8; 4] = [0; 4] }"),
        ("Row.parts", "pub fn Row.parts(r: Row, by: u32) -> (u32, u32) { (r.first.wrapping_add(by), r.first) }"),
        ("Heap.next", "fn Heap.next(h: Heap) -> u8 requires h.top < 9 { h.top + 1 }"),
        ("LAST", "const LAST: u32 = 9"),
        ("only", "const only: u32 = 3"),
        ("Loop", "struct Loop { next: Option<Loop>, x: u8 }"),
    ];
    let mut known: crate::blood::Known = known.iter().map(|(n, t)| (n.to_string(), Ok(t.to_string()))).collect();
    let mut model = |s: &str| loop {
        match crate::blood::read("f", &format!("fn f{s}"), &known) {
            Ok(f) => return lower(&f),
            Err(e) => match e.downcast::<crate::blood::Needs>() {
                Ok(needs) => drop(known.insert(needs.0, Err("missing".into()))),
                Err(e) => return Err(e),
            },
        }
    };
    let mut check = |s: &str| {
        let m = model(s).unwrap_or_else(|e| panic!("{s}: {e:#}"));
        let show = |v: Vec<u64>| m.inputs.iter().zip(v).map(|(i, v)| format!("{}={}", i.name, i.show(v))).collect::<Vec<_>>().join(" ");
        m.claims.into_iter().map(|c| c.cert.unwrap().answer.map_or_else(show, |_| "ok".into())).collect::<Vec<_>>()
    };
    let ok = ["ok", "ok"];
    // Construction, update and assignment.
    assert_eq!(
        check(
            "(x:u32)->Row ensures { r => r.first == 4 && r.small == 8 && r.form == .App(x, 1) } { let r = Row { form: .App(x, 1), first: LAST }\n r.first = 4\n r.small += 1\n r }"
        ),
        ok
    );
    assert_eq!(check("(r:Row)->Row ensures { s => s.first == 1 && s.form == r.form && s.small == r.small } { Row { first: 1, ..r } }"), ok);
    assert_eq!(check("(a:u8,b:u8)->(u8, u8) ensures { p => p.0 <= p.1 && (p.0 == a || p.1 == a) } { if a < b { (a, b) } else { (b, a) } }"), ok);
    // A part that isn't used can still trap.
    assert_eq!(check("(x:u8)->u8 { (x + 1, 3u8).1 }"), ["x=255"]);
    assert_eq!(check("(x:u8)->u8 { let p = (x + 1, 3u8)\n p.1 }"), ["x=255"]);
    // Methods, their contracts and destructuring.
    assert_eq!(check("(r:Row)->bool ensures { b => b } { let (a, b) = r.parts(1)\n a == b.wrapping_add(1) }"), ok);
    assert_eq!(check("(h:Heap)->u8 { h.next() }"), ["h.top=9"]);
    assert_eq!(check("(h:Heap)->u8 { Heap.next(h) }"), ["h.top=9"]);
    // Every kind of pattern.
    let weigh = "match f { .Var => 0, .App(a, _) if a > 3 => a, .App(a, b) => { let c = a\n c ^ b } .Note { a, .. } => a.to_u32(), Form.One(x) => x }";
    assert_eq!(
        check(&format!(
            "(f:Form)->u32 ensures {{ r => (f != .App(9, 1) || r == 9) && (f != .App(3, 1) || r == 2) && (f != .Note {{ a: 6 }} || r == 6) }} {{ {weigh} }}"
        )),
        ok
    );
    assert_eq!(check("(f:Form)->u32 ensures { r => r < 5 } { if f is .App(a, b) && a < b { return b - a }\n 0 }")[0], "ok");
    assert_eq!(check("(f:Form)->bool ensures { b => b == (f == .Var || f is .One(_)) } { f is .Var | .One(_) }"), ok);
    assert_eq!(check("(f:Form)->u32 ensures { r => f is .App(_, _) || r == LAST } { let .App(p, q) = f else { return LAST }\n p & q }"), ok);
    assert_eq!(check("(o:Option<u32>)->u32 ensures { r => r >= 1 } { match o { .Some(v) => std.num.max(v, 1), .None => LAST } }"), ok);
    assert_eq!(
        check("(k:u8)->Option<u8> ensures { o => o is .Some(v) && v < 7 || k > 2 } { match k { 0 => .Some(1), 1 | 2 => Option.Some(5), _ => .None } }"),
        ok
    );
    assert_eq!(check("(a:u8,b:u8)->u8 ensures { r => r <= a && r <= b && (r == a || r == b) } { std.num.min(a, b) }"), ok);
    // The last variant stands for every tag that no value has.
    assert_eq!(check("(f:Form)->u8 ensures { r => r > 0 } { match f { .Var => 1, .App(_, _) => 2, .Note { .. } => 3, .One(_) => 0 } }"), ["ok", "f=.One"]);
    assert_eq!(check("(f:Form)->bool ensures { b => b } { f == .Var || f is .App(_, _) || f is .Note { .. } || f is .One(_) }"), ok);
    // Fields of another variant never count.
    assert_eq!(check("(f:Form,g:Form)->bool ensures { b => b || f != .Var || g != .Var } { f == g }"), ok);
    // A brace after a variant can hold its fields or be the block.
    assert_eq!(check("(f:Form,x:u8)->u8 ensures { r => r == 0 || r == x } { if f is .Var { x } else { 0 } }"), ok);
    assert_eq!(
        check(
            "(f:Form)->u8 ensures { r => f is .Note { a, .. } && r == a || r == 2 } { if f is .Note { a, .. } && a > 1 { return a }\n let n: u8 = 1\n if f is .Note { a: 9, .. } { n = 5 } else if f is .Note { a, b } { n = 2 }\n if f is .Note { b, .. } { n = 2 }\n 2 }"
        ),
        ok
    );
    assert_eq!(check("(f:Form)->u32 ensures { r => r == 1 || f is .One { only } && r == only } { let .One { only } = f else { return 1 }\n only }"), ok);
    // Outside the scope of a pattern, its name means the constant again.
    let scope = |e: &str| format!("(f:Form,g:Form)->bool ensures {{ b => b == {e} }} {{ true }}");
    for (e, holds) in [
        ("(!(f is .One(only)) || only == 3 || f != .One(3))", true),
        ("(!(f is .One(only)) || !(g is .App(a, _)) || a == 1 || only == 1 || g != .App(1, 1) || f != .One(1))", true),
        ("((f is .One(only)) && only != 3 || only == 3)", true),
        ("(f is .One(only) && only != 3 || only == 3)", true),
        ("(true && !(f is .One(only)) || only == 3)", true),
        ("(!!(f is .One(only)) || only == 3)", true),
        ("((f is .One(only)) == true || only == 3)", true),
        ("(!(f is .One(only)) || only == 3)", false),
    ] {
        assert_eq!(check(&scope(e))[1] == "ok", holds, "{e}");
    }
    // Statements in arms.
    assert_eq!(
        check("(f:Form)->u8 ensures { r => r <= 4 } { let n: u8 = 1\n match f { .Var => { n += 1 } .App(_, _) => { return 4 } _ => { n = 3 } }\n n }"),
        ok
    );
    for bad in [
        "(a:Bare,b:Bare)->bool { a == b }",
        "(h:Heap,g:Heap)->bool { h == g }",
        "(h:Heap)->str { h.name.trim() }",
        "(l:Loop)->u8 { l.x }",
        "(r:Row)->u32 { r.missing }",
        "(r:Row)->u32 { r.first.parts(1) }",
        "(f:Form)->u8 { match f { .Var => 1, .Gone => 2, _ => 3 } }",
        "(f:Form)->u32 { match f { .App(a, _) | .One(a) if a > 3 => a, _ => 3 } }",
        "(f:Form)->u8 { match f { .Var => 1, _ if true => 3 } }",
        "(x:u8)->Row { Row { first: 1 } }",
        "(x:u8)->Row { Row { form: .Var, first: 1, first: 2 } }",
        "(x:u8)->u8 { let y = .Var\n x }",
        "(x:u8)->u8 { (x, x) }",
    ] {
        assert!(model(bad).is_err(), "{bad}");
    }
    // Only what the function reads is in the theorem.
    let m = model("(r:Row, h:Heap)->u8 requires h.top > 1 { h.top - 1 }").unwrap();
    assert_eq!(m.inputs.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["h.top"]);
    assert!(m.goals.contains("(x0 : W.W8) →") && !m.goals.contains("x1"));
}
#[test]
fn sequences() {
    let known = [
        ("Node", "@derive(Copy, Eq)\npub enum Node { Var(u32), App(u32, u32), Unit }"),
        ("Row", "@derive(Copy, Eq)\npub struct Row { node: Node, loose: u32 }"),
        ("Store", "pub struct Store { rows: Vec<Row> = [], lists: Vec<Vec<u32>> = [], names: Vec<str> = [], base: u32 = 0 }"),
        ("Store.at", "pub fn Store.at(s: Store, t: u32) -> Node { s.rows[t.to_u64()].node }"),
    ];
    let known: std::cell::RefCell<crate::blood::Known> = std::cell::RefCell::new(known.iter().map(|(n, t)| (n.to_string(), Ok(t.to_string()))).collect());
    let model = |s: &str| loop {
        let read = crate::blood::read("f", &format!("fn f{s}"), &known.borrow());
        match read {
            Ok(f) => return lower(&f),
            Err(e) => match e.downcast::<crate::blood::Needs>() {
                Ok(needs) => drop(known.borrow_mut().insert(needs.0, Err("missing".into()))),
                Err(e) => return Err(e),
            },
        }
    };
    let check = |s: &str| {
        let m = model(s).unwrap_or_else(|e| panic!("{s}: {e:#}"));
        let show = |c: &Certificate| match &c.answer {
            Ok(_) => "ok".to_owned(),
            Err(v) => m.describe(v, &c.tables).into_iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" "),
        };
        m.claims.iter().map(|c| c.cert.as_ref().map_or("open".into(), show)).collect::<Vec<_>>()
    };
    let ok = ["ok", "ok"];
    // Each read needs a bound, and an empty sequence has no last element.
    assert_eq!(check("(v:Vec<u32>,i:u64)->u32 { v[i] }"), ["v.len()=0 i=0"]);
    assert_eq!(check("(v:Vec<u32>,i:u64)->u32 requires i < v.len() { v[i] }"), ["ok"]);
    assert_eq!(check("(v:[u32],i:u64)->u32 { if i < v.len() { v[i] } else { 0 } }"), ["ok"]);
    assert_eq!(check("(v:Vec<u8>)->u8 { if v.is_empty() { return 0 }\n v[v.len() - 1] }"), ["ok"]);
    assert!(check("(v:Vec<u8>)->u8 { v[v.len() - 1] }")[0].starts_with("v.len()=0"));
    // A length is far from the largest word.
    assert_eq!(check("(v:Vec<u8>)->u64 ensures { n => n > 0 } { v.len() + 1 }"), ok);
    // Equal indexes give equal elements, also when an index is a local name.
    assert_eq!(check("(v:Vec<u32>,i:u64)->bool requires i < v.len() ensures { b => b } { let j = i\n v[i] == v[j] }"), ok);
    // A read at another index can differ. What Box can't relate stays open.
    assert!(check("(v:Vec<u8>,i:u64,j:u64)->bool requires i < v.len() && j < v.len() ensures { b => b } { v[i] == v[j] }")[1].contains("v["));
    assert_eq!(
        check(
            "(v:Vec<u8>,i:u8,j:u8)->bool requires i.to_u64() < v.len() && j.to_u64() < v.len() ensures { b => i != j || b } { v[i.to_u64()] == v[j.to_u64()] }"
        )[1],
        "open"
    );
    // A parenthesis on a new line starts another expression.
    assert_eq!(check("(s:Store)->u32 ensures { r => r == s.base } { let x = s.base\n (x) }"), ok);
    // An index that comes from an element.
    assert_eq!(check("(v:Vec<u32>,i:u64)->u32 { if i < v.len() && v[i].to_u64() < v.len() { v[v[i].to_u64()] } else { 0 } }"), ["ok"]);
    // Structured elements, sequences inside sequences, and names for a part of a value that is computed.
    assert_eq!(
        check("(s:Store,t:u32)->u32 requires t.to_u64() < s.rows.len() ensures { r => r == s.rows[t.to_u64()].loose } { s.rows[t.to_u64()].loose }"),
        ok
    );
    let head = "{ if s.at(t) is .App(f, _) { f } else { t } }";
    assert_eq!(
        check(&format!("(s:Store,t:u32)->u32 requires t.to_u64() < s.rows.len() ensures {{ r => s.rows[t.to_u64()].node is .App(_, _) || r == t }} {head}")),
        ok
    );
    assert_eq!(check(&format!("(s:Store,t:u32)->u32 requires t.to_u64() < s.rows.len() ensures {{ r => !(s.at(t) is .App(f, _)) || r == f }} {head}")), ok);
    assert!(check(&format!("(s:Store,t:u32)->u32 {head}"))[0].starts_with("s.rows.len()=0"));
    assert!(
        check("(s:Store,t:u32)->bool requires t.to_u64() < s.rows.len() ensures { b => b } { !(s.at(t) is .App(3, _)) }")[1]
            .contains("s.rows[0].node=.App s.rows[0].node.App.0=3")
    );
    assert_eq!(check("(s:Store,i:u64,j:u64)->u32 { if i < s.lists.len() && j < s.lists[i].len() { s.lists[i][j] } else { 0 } }"), ["ok"]);
    assert_eq!(check("(s:Store,i:u64)->bool { s.names.len() > i }"), ["ok"]);
    for bad in ["(v:Vec<u8>)->u64 { v[1..=2].len() }", "(v:Vec<u8>)->u8 { v.pop() }"] {
        assert!(model(bad).is_err(), "{bad}");
    }
}
#[test]
fn effects() {
    let known = [
        ("P", "@derive(Copy, Eq)\npub struct P { x: u32 = 0, y: u32 = 0 }"),
        ("Q", "pub struct Q { p: P, name: str = \"q\", cells: Vec<u32>, n: u32 = 0 }"),
        ("Bad", "@derive(Copy, Eq)\npub struct Bad { at: u32 }"),
        (
            "Wide",
            "pub struct Wide { t: u32 = std.u32.MAX, used: [u32; 5] = [0; 5], ids: Map<Vec<u32>, u32> = Map.new(), rows: Vec<Vec<u32>> = [], text: str = \"a\" }",
        ),
        ("Cell", "pub struct Cell { list: Vec<std.sync.Atomic<u64>> = [], why: Box<Bad>, more: Map<u32, std.sync.Atomic<u64>> = Map.new(), n: u32 }"),
        ("wraps", "@overflow(wrap)\nfn wraps(a: u8, b: u8) -> u8 { let x = a\n x += b\n x -= 1\n x * 3 }"),
        ("far", "@overflow(wrap)\n@inline(always)\nfn far(a: u8, n: u8) -> u8 { a << n }"),
        ("over", "fn over(a: u8, b: u8) -> u8 { a + b }"),
        ("over_wrap", "@overflow(wrap)\nfn over_wrap(a: u8, b: u8) -> u8 { over(a, b) }"),
        ("back", "@overflow(wrap)\nfn back(v: [u8], i: u64) -> u8 { v[i - 1] }"),
        ("tight", "@overflow(wrap)\nfn tight(a: u8) -> u8 ensures { r => r == a + 1 } { a + 1 }"),
        ("Sum", "pub enum Sum { None, Pair(u32, u32) }"),
        ("Seen", "@derive(Copy)\npub struct Seen { id: u32 = 9, seen: [u32; 4] = [0; 4] }"),
        ("total", "fn total(v: [u32]) -> u64 { v.len() }"),
        ("Late", "pub struct Late { n: u32 = 0, used: [u32; 5] = [first(); 5] }"),
        ("Odd", "pub enum Odd { Much, Text(str) }"),
        ("P.up", "fn P.up(mut p: P, by: u32) -> u32 { p.x = p.x.wrapping_add(by)\n p.x }"),
        ("P.clear", "fn P.clear(mut p: P) ensures { _ => p.x == 0 } { p.x = 0 }"),
        ("safe", "fn safe(mut p: P, n: u32) -> u32 fails { Bad } ensures { r => r <= 9 } { p.x = n\n if n > 9 { fail Bad { at: n } }\n p.y = n\n n }"),
        (
            "both",
            "fn both(n: u32) -> u32 fails { Bad, Odd } { if n == 1 { fail .Much }\n if n == 2 { fail .Text(\"no\") }\n if n == 3 { fail Bad { at: 3 } }\n n }",
        ),
    ];
    let known: std::cell::RefCell<crate::blood::Known> = std::cell::RefCell::new(known.iter().map(|(n, t)| (n.to_string(), Ok(t.to_string()))).collect());
    known.borrow_mut().insert("Box.new".into(), Err("Blood takes it for std.Box.new".into()));
    let model = |s: &str| loop {
        let read = crate::blood::read("f", &format!("fn f{s}"), &known.borrow());
        match read {
            Ok(f) => return lower(&f),
            Err(e) => match e.downcast::<crate::blood::Needs>() {
                Ok(needs) => drop(known.borrow_mut().insert(needs.0, Err("missing".into()))),
                Err(e) => return Err(e),
            },
        }
    };
    let check = |s: &str| {
        let m = model(s).unwrap_or_else(|e| panic!("{s}: {e:#}"));
        let show = |c: &Certificate| match &c.answer {
            Ok(_) => "ok".to_owned(),
            Err(v) => m.describe(v, &c.tables).into_iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" "),
        };
        m.claims.iter().map(|c| c.cert.as_ref().map_or("open".into(), show)).collect::<Vec<_>>()
    };
    let ok = ["ok", "ok"];
    // In a contract a `mut` parameter has its last value, except in `requires`.
    assert_eq!(check("(mut p:P)->u32 ensures { r => p.x == 7 && r == 1 } { p.x = 7\n 1 }"), ok);
    assert_eq!(check("(mut p:P) requires p.x == 1 ensures { _ => p.x == 2 && p.y == 5 } { p.x += 1\n p.y = 5 }"), ok);
    assert_eq!(check("(mut p:P,c:bool)->u32 ensures { r => p.x == 1 && r == 0 || p.x == 2 && r == 1 } { if c { p.x = 1\n return 0 }\n p.x = 2\n 1 }"), ok);
    // Bounds of the integers, defaults without a model, and `move`.
    for s in [
        "(a:u64)->bool ensures { b => b == (a >= 4294967295) } { a >= std.u32.MAX.to_u64() }",
        "()->bool ensures { b => b } { std.u8.MAX == 255 && std.u16.MAX == 65535 && std.u64.MAX - std.u64.MIN == 18446744073709551615 }",
        "(n:u32)->bool ensures { b => b } { let w = Wide { t: n }\n w.t == n && w.rows.len() == 0 && (Wide {}).t == 4294967295 }",
        "(w:[u8])->bool ensures { b => b } { let v: [u8] = w\n v.len() == w.len() }",
        "(mut v:Vec<u32>, move x:u32) ensures { _ => v.len() > 0 } { v.push(move x) }",
    ] {
        assert_eq!(check(s), ok, "{s}");
    }
    // `>>` can end two types. A Box holds a value that Box doesn't know.
    for s in [
        "(c:Cell)->bool ensures { b => b } { let d = Cell { why: Box.new(Bad { at: 3 }), n: c.n }\n d.n == c.n && d.list.len() == 0 }",
        // As in the VM: 255 + 2 - 1 is 0, a shift takes its count modulo 8.
        "()->bool ensures { b => b } { wraps(255, 2) == 0 && wraps(3, 1) == 9 && far(1, 8) == 1 && far(200, 1) == 144 }",
        "(a:u8,b:u8)->u8 ensures { r => r == a.wrapping_add(b).wrapping_sub(1).wrapping_mul(3) } { wraps(a, b) }",
    ] {
        assert_eq!(check(s), ok, "{s}");
    }
    // A variant can start a line. A field there still belongs to the line before.
    assert_eq!(
        check("(v:Vec<(u32,u32)>, i:u64)->Sum requires i < v.len() ensures { r => r is .Pair(x, y) && x == v[i].0 } { let (a, b) = v[i]\n .Pair(a, b) }"),
        ok
    );
    assert_eq!(check("(p:P)->bool ensures { b => b } { let x = p\n .x\n x == p.x }"), ok);
    // An atomic word and the high half of a product have any value. Their parts run.
    for (s, safe) in [
        ("(c:Cell, i:u64)->u64 requires i < c.list.len() { c.list[i].load(.Relaxed) & 7 }", true),
        ("(c:Cell, i:u64)->u64 { c.list[i].load(.Relaxed) & 7 }", false),
        ("(c:Cell, i:u64)->u64 requires i < c.list.len() { c.list[i].load(.Relaxed) + 1 }", false),
        ("(c:Cell, n:u64) requires c.list.len() == 1 { c.list[0].store(n, .Release) }", true),
        ("(c:Cell, n:u64) requires c.list.len() == 1 { c.list[0].store(n + 1, .Release) }", false),
        ("(c:Cell)->bool requires c.list.len() == 1 { c.list[0].fetch_or(8, .Relaxed) > 0 }", true),
        ("(a:u64)->u64 { a.wrapping_mul(3) ^ a.mul_hi(3) }", true),
        ("(a:u64)->u64 { a.mul_hi(a + 1) }", false),
    ] {
        assert_eq!(check(s)[0] == "ok", safe, "{s}");
    }
    assert_ne!(check("(c:Cell)->bool requires c.list.len() == 1 ensures { b => b } { c.list[0].load(.Relaxed) == c.list[0].load(.Relaxed) }"), ok);
    assert_ne!(check("(a:u8)->u8 ensures { r => r == 0 } { a.mul_hi(2) }"), ok);
    // The length of an array is part of its type. Everything here passed in the VM.
    for s in [
        "(a:[u32; 4])->u64 ensures { n => n == 4 } { a.len() }",
        "(a:[u32; 4], i:u64)->u32 requires i < 4 ensures { r => r == a[i] } { a[i] }",
        "(mut a:[u32; 4], i:u64, x:u32) requires i < 4 ensures { _ => a[i] == x && a.len() == 4 } { a[i] = x }",
        "()->u32 ensures { r => r == 0 } { let r = Seen {}\n let s = r\n s.seen[1] = 5\n r.seen[1] }",
        "()->[u32; 3] ensures { r => r[2] == 3 } { [1, 2, 3] }",
        "()->bool ensures { b => b } { let g: [[u8; 2]; 3] = [[1, 2], [3, 4], [5, 6]]\n g[2][1] == 6 && g[0].len() == 2 }",
        "()->u32 ensures { r => r == 9 } { let v = [Seen {}; 5]\n v[4].id }",
        "(a:[u32; 4])->bool ensures { b => b } { total(a) == 4 && total(a[1..3]) == 2 }",
        "(x:u32)->bool ensures { b => b } { let a: [u32; 2] = [x, 1]\n a[0] == x && a[1] == 1 }",
    ] {
        assert_eq!(check(s), ok, "{s}");
    }
    assert_eq!(check("(a:[u32; 4], i:u64)->u32 { a[i] }"), ["i=4"]);
    assert_eq!(check("(a:[u32; 4])->u32 ensures { r => r == 0 } { a[3] }")[0], "ok");
    assert_ne!(check("(a:[u32; 4])->u32 ensures { r => r == 0 } { a[3] }"), ok);
    assert_ne!(check("(a:[u32; 4])->u64 { a[2..5].len() }")[0], "ok");
    assert_eq!(check("(a:[u32; 4])->u32 { let t: u32 = 0\n for x in a { t = t.wrapping_add(x) }\n for i in 0..a.len() { t = t ^ a[i] }\n t }"), ["ok"]);
    assert_eq!(check("(mut a:[u32; 4]) { for x in mut a { x = 0 }\n a[3] = 1 }"), ["ok"]);
    assert!(model("(mut a:[u32; 4]) { a.push(1) }").is_err() && model("()->[u32; 3] { [1, 2] }").is_err());
    // The attribute reaches no called function and no clause, and an index that wrapped is outside.
    assert_ne!(check("(a:u8,b:u8)->u8 { over_wrap(a, b) }")[0], "ok");
    assert_ne!(check("(v:[u8])->u8 requires v.len() > 0 { back(v, 0) }")[0], "ok");
    assert_ne!(check("(a:u8)->u8 { tight(a) }")[0], "ok");
    assert_ne!(check("(a:u32)->u32 { let b = Box.new(a + 1)\n a }")[0], "ok");
    // Whether a sequence contains something is open, and the argument runs.
    assert_eq!(check("(v:Vec<u32>, a:u32)->bool { v.contains(a) }"), ["ok"]);
    assert_ne!(check("(v:Vec<u32>, a:u32)->bool { v.contains(a + 1) }"), ["ok"]);
    assert_ne!(check("(v:Vec<u32>, a:u32)->bool ensures { b => !b } { v.contains(a) }"), ok);
    // What a str has as its bytes stays open, and so does what a Map holds. A default that runs code is refused.
    assert_ne!(check("(w:str)->bool ensures { b => b } { let v: [u8] = w\n v.len() == 0 }"), ok);
    assert_ne!(check("()->bool ensures { b => b } { let w = Wide {}\n w.ids.lookup([1]) is .None }"), ok);
    assert!(model("()->u32 { (Late {}).n }").is_err() && model("()->u32 { std.u32.BITS }").is_err());
    // Calls change the caller's value in order. What was read before keeps its value.
    assert_eq!(check("(p:P)->bool ensures { b => b } { let q = P { x: 1 }\n let a = q.x + q.up(2) + q.x\n a == 7 && q.x == 3 }"), ok);
    assert_eq!(check("(q:Q)->bool requires q.n < 9 ensures { b => b } { let r = q\n let a = r.p.up(1)\n r.p.x == a && r.n == q.n && r.p.y == q.p.y }"), ok);
    assert_eq!(check("(mut p:P)->u32 ensures { r => p.x == 0 && r == 3 } { p.clear()\n 3 }"), ok);
    assert_eq!(check("(mut p:P) ensures { _ => p.x == 0 } { P.clear(mut p) }"), ok);
    // A condition changes the value for both arms.
    assert_eq!(check("(p:P)->bool ensures { b => b } { let q = P { x: 1 }\n if q.up(1) == 5 { return false }\n q.x == 2 }"), ok);
    // A failure keeps the changes before it, and promises nothing about the result.
    assert_eq!(
        check(
            "(n:u32)->bool ensures { b => b } { let p = P {}\n let r = safe(mut p, n) ?? 77\n if n > 9 { r == 77 && p.x == n && p.y == 0 } else { r == n && p.y == n } }"
        ),
        ok
    );
    assert_eq!(check("(mut p:P,n:u32)->u32 fails { Bad } ensures { r => r <= 10 && p.y == n } { let a = safe(mut p, n)?\n a + 1 }"), ok);
    assert_eq!(check("(mut p:P,n:u32)->u32 fails { Bad } ensures { r => r <= 9 } { let a = safe(mut p, n)?\n a + 1 }"), ["ok", "p.y=0 n=9"]);
    // The same in two clauses: neither promises anything about a failure, and each sees the last value of `p`.
    assert_eq!(check("(mut p:P,n:u32)->u32 fails { Bad } ensures { r => r <= 10 } ensures { _ => p.y == n } { let a = safe(mut p, n)?\n a + 1 }"), ok);
    assert_eq!(
        check("(mut p:P,n:u32)->u32 fails { Bad } ensures { _ => p.y == n } ensures { r => r <= 9 } { let a = safe(mut p, n)?\n a + 1 }"),
        ["ok", "p.y=0 n=9"]
    );
    assert_eq!(check("(n:u32)->u32 fails { Odd, Bad } ensures { r => r == 0 || r > 3 } { both(n)? }"), ok);
    assert_eq!(check("(n:u32)->u32 fails { Odd, Bad } ensures { r => r != 4 } { match n { 0 => fail .Much, 1 => both(n)?, _ => both(n)? } }"), ["ok", "n=4"]);
    assert_eq!(check("(o:Option<u32>)->Option<u32> ensures { r => (r is .None) == (o is .None) } { let v = o?\n return .Some(v & 1) }"), ok);
    // Statements in a match, and a match that ends the function.
    assert_eq!(
        check(
            "(mut p:P,n:u8) ensures { _ => p.x == 0 || n > 0 && p.x == n.to_u32() } { p.x = n.to_u32()\n match n { 0 => p.clear(), 1 => { p.x = 1 }, _ => {} }\n p.y = 1 }"
        ),
        ok
    );
    // What a struct holds without a model is handed on.
    assert_eq!(check("(mut q:Q,i:u64) requires i < q.cells.len() ensures { _ => q.n == q.cells[i] } { q.n = q.cells[i] }"), ok);
    assert_eq!(check("()->str { \"text\" }"), ["ok"]);
    // An effect counts only if its part runs.
    assert_eq!(check("(c:bool)->bool ensures { r => r == c } { let p = P {}\n c && p.up(1) == 1 && p.x == 1 || p.x == 9 }"), ok);
    assert_eq!(check("(c:bool)->u32 ensures { r => (r == 2) == c && r <= 2 } { let p = P {}\n let x = if c { p.up(1) } else { 0 }\n x + p.x }"), ok);
    assert_eq!(
        check(
            "(n:u32)->bool fails { Bad } ensures { r => r } { let p = P {}\n let x = if n > 1 { safe(mut p, n)? } else { 0 }\n n > 1 || x == 0 && p.x == 0 }"
        ),
        ok
    );
    for bad in [
        "(n:u32)->u32 { let p = P {}\n safe(mut p, n)? }",
        "(n:u32)->u32 { let p = P {}\n safe(mut p, n) }",
        "(n:u32)->u32 { let p = P {}\n 1 + safe(mut p, n) ?? 3 }",
        "(n:u32)->u32 { let p = P {}\n p.x += p.up(1)\n p.x }",
        "(n:u32)->u32 { let p = P {}\n safe(p, n) ?? 3 }",
        "(n:u32)->u32 { n + 1\n n }",
        "(n:u32) { n }",
        "(n:u32)->u32 { fail Bad { at: 1 } }",
    ] {
        assert!(model(bad).is_err(), "{bad}");
    }
}

/// One diagram of all paths is too large here. The clause then rests on the theorem about safety.
#[test]
fn paths_rest_on_safety() {
    let known = |body: &str| {
        let types = [("T", "pub struct T { level: u32, size: u32 }"), ("Full", "pub struct Full { by: u32 }")];
        let known = types.iter().map(|(n, t)| (n.to_string(), Ok(t.to_string()))).collect();
        let text = format!(
            "fn f(mut t: T, by: u32) -> u32 fails {{ Full }} requires t.level <= t.size ensures {{ r => r + by == t.level && t.level <= t.size }} {{ {body}\n let r = t.level\n t.level += by\n r }}"
        );
        lower(&crate::blood::read("f", &text, &known).unwrap()).unwrap()
    };
    let proved = known("if by > t.size - t.level { fail Full { by } }");
    let texts = proved.claims.iter().map(|c| c.cert.as_ref().unwrap().answer.as_ref().unwrap()).collect::<Vec<_>>();
    assert!(texts[1].contains("checked_safe_f x0 x1 x2"));
    // A safety claim that is refuted supports nothing.
    let refuted = known("if by > t.size { fail Full { by } }");
    assert!(refuted.claims[0].cert.as_ref().unwrap().answer.is_err());
    assert!(!refuted.lib().contains("(checked_safe_f") && refuted.claims[1].cert.as_ref().is_ok_and(|c| c.answer.is_err()));
}

#[test]
fn loops() {
    let known = [("P", "@derive(Copy, Eq)\npub struct P { x: u8 = 0, y: u8 = 0 }"), ("Bad", "pub struct Bad { at: u8 }")];
    let known: crate::blood::Known = known.iter().map(|(n, t)| (n.to_string(), Ok(t.to_string()))).collect();
    let read = |s: &str| {
        let mut known = known.clone();
        loop {
            match crate::blood::settle("f", &format!("fn f{s}"), &known) {
                Err(e) if e.downcast_ref::<crate::blood::Needs>().is_some() => {
                    known.insert(e.downcast::<crate::blood::Needs>().unwrap().0, Err("missing".into()));
                }
                other => return other,
            }
        }
    };
    let check = |s: &str| {
        let f = read(s).unwrap_or_else(|e| panic!("{s}: {e:#}"));
        assert!(!f.loops.is_empty());
        let claims = lower(&f).unwrap().claims;
        claims.iter().map(|c| c.cert.as_ref().is_ok_and(|c| c.answer.is_ok())).collect::<Vec<_>>()
    };
    let good = [true, true];
    // The count stays below the bound, so neither the sum nor the read can trap.
    assert_eq!(check("(n:u8)->u8 ensures { r => r == n } { let i: u8 = 0\n while i < n { i += 1 }\n i }"), good);
    assert_eq!(check("(n:u8)->u8 ensures { r => r >= n } { let i: u8 = 0\n while i != n { i += 1 }\n i }"), good);
    assert_eq!(check("(v:[u8],x:u8)->bool { let i: u64 = 0\n while i < v.len() && v[i] != x { i += 1 }\n i < v.len() }"), [true]);
    assert_eq!(
        check(
            "(v:[u8],x:u8)->Option<u64> ensures { r => r is .None || r is .Some(i) && i < v.len() && v[i] == x } { for i in 0..v.len() { if v[i] == x { return .Some(i) } }\n return .None }"
        ),
        good
    );
    assert_eq!(check("(v:[u8],x:u8)->bool { for y in v { if y == x { return true } }\n false }"), [true]);
    assert_eq!(check("(v:[u8],x:u8)->u64 ensures { r => r <= v.len() } { let n: u64 = 0\n for y in v { if y == x { n += 1 } }\n n }"), good);
    assert_eq!(check("(n:u8)->u8 ensures { r => r == n } { let c: u8 = 0\n for i in 0..n { c += 1\n i += 1 }\n c }"), good);
    // Only the changed part of a struct is open after the loop.
    assert_eq!(check("(mut p:P,n:u8) ensures { _ => p.y == 3 && p.x <= n } { p = P { x: 0, y: 3 }\n while p.x < n { p.x += 1 } }"), good);
    // What `break`, `continue`, `return` and a failure skip.
    assert_eq!(
        check("(n:u8)->u8 ensures { r => r == 7 || r == n } { let i: u8 = 0\n loop { if i == n { break }\n i += 1\n if i < 7 { continue }\n return 7 }\n i }"),
        [true, true]
    );
    assert_eq!(check("(n:u8)->u8 fails { Bad } ensures { r => r == 0 } { for i in 0..=n { if i > 3 { fail Bad { at: i } } }\n 0 }"), good);
    assert_eq!(check("(n:u8) { for _ in 0..3 { for j in 0..=n { let k = j & 7\n if k == 9 { break } } } }"), [true]);
    // Each of these is wrong for some number of turns.
    assert_eq!(check("(n:u8)->u8 ensures { r => r == n } { let c: u8 = 0\n for i in 0..n { if i == 9 { break }\n c += 1 }\n c }"), [true, false]);
    assert_eq!(check("(n:u8)->u8 { let c: u8 = 250\n for i in 0..n { c += 1 }\n c }"), [false]);
    assert_eq!(check("(v:[u8],n:u64)->u8 { let s: u8 = 0\n for i in 0..n { s = v[i] }\n s }"), [false]);
    assert_eq!(check("(n:u8)->u8 ensures { r => r < n } { let i: u8 = 0\n while i < n { i += 1 }\n i }"), [true, false]);
    assert_eq!(check("(n:u8)->u8 { let i: u8 = 0\n while i <= n { i += 1 }\n i }"), [false]);
    // The bounds of a range stay what they were before the first turn, and a new name starts again in each turn.
    assert_eq!(check("(n:u8)->u8 ensures { r => r == n } { let m = n\n let c: u8 = 0\n for i in 0..m { m = 0\n c += 1 }\n c }"), good);
    assert_eq!(check("(n:u8)->u8 ensures { r => r <= 1 } { let c: u8 = 0\n for i in 0..n { let q: u8 = 0\n q += 1\n c = q }\n c }"), [true, false]);
    let f = read("(n:u8)->u8 { let i: u8 = 0\n while i < n { i += 1 }\n i }").unwrap();
    assert!(!f.plain() && lower(&f).unwrap().claims[0].text.contains("at any turn of a loop or depth of a call"));
    assert_eq!(check("(n:u8)->u8 ensures { r => r == n } { let x = loop { break n }\n x }"), good);
    assert_eq!(check("(n:u8)->u8 ensures { r => (r == 1) == (n > 1) } { let x = if n > 1 { while n > 3 { }\n 1 } else { 2u8 }\n x }"), good);
    assert_eq!(check("(n:u8)->u8 ensures { r => r == n } { for i in 0..n { } else { }\n n }"), good);
    for bad in [
        "(n:u8)->u8 { let i = 0\n while i < 3 { i += 1 }\n n }",
        "(n:u8)->u8 { while n > 3 { } else { }\n n }",
        "(n:u8)->u8 { loop { break 3 }\n n }",
        "(n:u8)->u8 { break }",
    ] {
        assert!(read(bad).is_err(), "{bad}");
    }
}

/// A caller asks for what a function with a loop needs, and knows its clause alone.
#[test]
fn calls_around_loops() {
    let known = [
        ("up", "fn up(n: u8) -> u8 requires n < 200 ensures { r => r == n } { let i: u8 = 0\n while i < n { i += 1 }\n i }"),
        ("vague", "fn vague(n: u8) -> u8 { let i: u8 = 0\n while i < n { i += 1 }\n i }"),
        ("wrong", "fn wrong(n: u8) -> u8 ensures { r => r == 7 } { let i: u8 = 0\n while i < n { i += 1 }\n i }"),
        ("trap", "fn trap(n: u8) -> u8 { for i in 0..n { let x = 3 - i }\n n }"),
        ("over", "fn over(n: u8) -> u8 requires n < 100 ensures { r => r == n + 1 } { up(n) + 1 }"),
        ("P", "pub struct P { x: u8, y: u8 }"),
        ("P.fill", "fn P.fill(mut p: P) -> bool ensures { _ => p.x >= 9 } { while p.x < 9 { p.x += 1 }\n true }"),
        ("Bad", "pub struct Bad { at: u8 }"),
        (
            "until",
            "fn until(n: u8) -> u8 fails { Bad } ensures { r => r == n } { let i: u8 = 0\n while i < n { if i == 50 { fail Bad { at: i } }\n i += 1 }\n i }",
        ),
    ];
    let known: crate::blood::Known = known.iter().map(|(n, t)| (n.to_string(), Ok(t.to_string()))).collect();
    let check = |s: &str| {
        let f = crate::blood::settle("f", &format!("fn f{s}"), &known).unwrap_or_else(|e| panic!("{s}: {e:#}"));
        assert!(!f.loops.is_empty() && !f.plain());
        lower(&f).unwrap().claims.iter().map(|c| c.cert.as_ref().is_ok_and(|c| c.answer.is_ok())).collect::<Vec<_>>()
    };
    let good = [true, true];
    assert_eq!(check("(n:u8)->u8 requires n < 100 ensures { r => r == n + n } { up(n) + up(n) }"), good);
    assert_eq!(check("(n:u8)->u8 requires n < 90 ensures { r => r == n + 2 } { over(n) + 1 }"), good);
    assert_eq!(check("(n:u8)->u8 { up(n) }"), [false]);
    // Nothing but the clause is known.
    assert_eq!(check("(n:u8)->u8 ensures { r => r == n } { vague(n) }"), [true, false]);
    // A clause that is false, or a trap inside, counts against the caller. It proves nothing else.
    assert_eq!(check("(n:u8)->u8 ensures { r => r == 7 } { wrong(n) }"), [false, false]);
    assert_eq!(check("(n:u8)->u8 { trap(n) }"), [false]);
    assert_eq!(check("(n:u8)->u8 requires n < 5 { trap(n) }"), [true]);
    assert_eq!(check("(n:u8)->u8 ensures { r => r >= 9 && r < 255 } { let p = P { x: n, y: 3 }\n if p.fill() && p.x < 255 { return p.x }\n 9 }"), good);
    // The other field stays, since the function writes only `x`.
    assert_eq!(check("(n:u8)->u8 ensures { r => r == 3 } { let p = P { x: n, y: 3 }\n let b = p.fill()\n p.y }"), good);
    // Of what it writes, only the clause is known.
    assert_eq!(check("(n:u8)->u8 ensures { r => r == 9 || r == n } { let p = P { x: n, y: 3 }\n let b = p.fill()\n p.x }"), [true, false]);
    assert_eq!(check("(n:u8)->u8 fails { Bad } ensures { r => r == n } { let a = until(n)?\n a }"), good);
    assert_eq!(check("(n:u8)->u8 ensures { r => r == n || r == 77 } { until(n) ?? 77 }"), good);
    // In a loop, on each turn.
    assert_eq!(check("(n:u8) { for i in 0..n { if i < 200 { let a = up(i)\n if a != i { let x = 0 - a } } } }"), [true]);
    // The caller asks for the clause only where the call runs.
    assert_eq!(check("(n:u8)->bool ensures { r => r == (n > 3 && n < 9) } { n < 9 && up(n) > 3 }"), good);
    assert_eq!(check("(n:u8)->bool { n > 3 && up(n) == 3 }"), [false]);
    assert_eq!(check("(n:u8)->u8 ensures { r => r == 1 || r == 2 } { let x = if n > 1 { up(1) } else { 2 }\n x }"), good);
}

#[test]
fn shadows_strings_and_popcount() {
    let known = [
        ("T", "pub struct T { a: u32, note: str }"),
        ("up", "fn up(mut n: u8) -> u8 { n += 1\n n }"),
        ("say", "fn say(why: str) -> T { T { a: 3, note: \"$why ${why.clone()}\" } }"),
    ];
    let known: crate::blood::Known = known.iter().map(|(n, t)| (n.to_string(), Ok(t.to_string()))).collect();
    let read = |s: &str| {
        let mut known = known.clone();
        loop {
            match crate::blood::read("f", &format!("fn f{s}"), &known) {
                Err(e) if e.is::<crate::blood::Needs>() => drop(known.insert(e.downcast::<crate::blood::Needs>().unwrap().0, Err("missing".into()))),
                other => return other,
            }
        }
    };
    let check = |s: &str| {
        let f = read(s).unwrap_or_else(|e| panic!("{s}: {e:#}"));
        lower(&f).unwrap().claims.iter().map(|c| c.cert.as_ref().unwrap_or_else(|e| panic!("{s}: {e:#}")).answer.is_ok()).collect::<Vec<_>>()
    };
    let good = [true, true];
    // A new name hides the old one until its block ends. The old one never changes with it.
    assert_eq!(check("(n:u8)->bool requires n < 9 ensures { r => r } { let a = n\n let b = a + 1\n let a: u8 = a + 5\n a == n + 5 && b == n + 1 }"), good);
    assert_eq!(check("(n:u8)->bool ensures { r => r } { let a: u8 = 1\n if n == 1 { let a: u32 = 9\n a += 1\n if a != 10 { return false } }\n a == 1 }"), good);
    assert_eq!(
        check(
            "(o:Option<u8>)->u8 ensures { r => o is .Some(x) && r == x || o is .None && r == 1 } { let a: u8 = 1\n if o is .Some(a) && a > 3 { return a }\n match o { .Some(a) => a, .None => a } }"
        ),
        good
    );
    assert_eq!(check("(a:u8)->u8 requires a < 100 ensures { r => r == a + 1 } { let a = a + 1\n a }"), good);
    // The code in a string runs, from left to right.
    assert_eq!(check("(v:[u8],i:u64)->str { \"at $i: ${v[i]}\" }"), [false]);
    assert_eq!(check("(v:[u8],i:u64)->str requires i < v.len() { \"at $i: ${v[i]} $$ \\\" ${ if i == 0 { \"}\" } else { \"x${i - 1}\" } }\" }"), [true]);
    assert_eq!(check("(i:u8)->bool requires i < 9 ensures { r => r } { let n = i\n let s = \"${up(mut n)} $n ${up(mut n)}\"\n n == i + 2 }"), good);
    assert_eq!(check("(i:u8)->u32 ensures { r => r == 3 } { let t = say(\"no\")\n t.a }"), good);
    assert_eq!(check("()->str { r#\"a \"quoted\" ${x} \"# }"), [true]);
    assert_eq!(check("(x:u8)->u8 ensures { r => r <= 8 && (r == 0) == (x == 0) && (r == 8) == (x == 255) } { x.popcount() }"), good);
    assert_eq!(check("(x:u32)->u32 ensures { r => r <= 32 } { x.popcount() }"), good);
    for (x, n) in [(0u64, 0), (1, 1), (0b1011, 3), (u64::MAX, 64), (0x8000_0000_0000_0001, 2)] {
        assert_eq!(check(&format!("()->bool ensures {{ r => r }} {{ let x: u64 = {x}\n x.popcount() == {n} }}")), good, "{x}");
    }
    assert_eq!(check(r#"()->[u8] { b"a" }"#), [true]);
    assert_eq!(check(r#"()->u8 ensures { r => r == 97 } { b"a"[0] }"#), good);
    for bad in ["(t:T)->str { \"$t\" }", "(x:u8)->str { \"$y\" }", "(x:u8)->str { \"${x x}\" }", "()->[u8] { b\"\\n\" }"] {
        assert!(read(bad).is_err(), "{bad}");
    }
}

#[test]
fn recursion() {
    let known = [
        ("down", "fn down(n: u8) -> u8 ensures { r => r == 0 } { if n == 0 { 0 } else { down(n - 1) } }"),
        ("deep", "fn deep(n: u8) -> u8 ensures { r => r == 0 } { if n == 0 { 0 } else { deep(n - 2) } }"),
        ("false_step", "fn false_step(n: u8) -> u8 ensures { r => r == n } { if n == 7 { 0 } else if n < 9 { n } else { false_step(n - 9) + 9 } }"),
        ("even", "fn even(n: u8) -> bool ensures { r => r == (n & 1 == 0) } { if n == 0 { true } else { odd(n - 1) } }"),
        ("odd", "fn odd(n: u8) -> bool ensures { r => r == (n & 1 == 1) } { if n == 0 { false } else { even(n - 1) } }"),
        ("safe", "fn safe(n: u8) -> bool { n < 200 }"),
        ("held", "fn held(n: u8) -> u8 requires safe(n) ensures { r => safe(r) } { if n < 10 { n } else { held(n - 10) } }"),
    ];
    let known: crate::blood::Known = known.iter().map(|(n, t)| (n.to_string(), Ok(t.to_string()))).collect();
    let check = |name: &str, s: &str| {
        let mut known = known.clone();
        known.insert(name.into(), Ok(format!("fn {name}{s}")));
        let f = crate::blood::settle(name, &format!("fn {name}{s}"), &known).unwrap_or_else(|e| panic!("{s}: {e:#}"));
        assert!(f.loops.iter().any(|l| l.contains("calls itself")), "{s}");
        lower(&f).unwrap().claims.iter().map(|c| c.cert.as_ref().is_ok_and(|c| c.answer.is_ok())).collect::<Vec<_>>()
    };
    let good = [true, true];
    assert_eq!(check("f", "(n:u8)->u8 requires n < 200 ensures { r => r <= 1 } { if n < 2 { n } else { f(n - 2) } }"), good);
    assert_eq!(check("f", "(n:u8)->u8 ensures { r => r == n } { if n == 0 { 0 } else { f(n - 1) + 1 } }"), good);
    // The inner call has to meet `requires`, and nothing but `ensures` is known of it.
    assert_eq!(check("f", "(n:u8)->u8 requires n < 200 { if n == 0 { 0 } else { f(n + 1) } }"), [false]);
    assert_eq!(check("f", "(n:u8)->u8 { if n == 0 { 0 } else { f(n - 1) + 1 } }"), [false]);
    assert_eq!(check("f", "(n:u8)->u8 ensures { r => r == n } { if n == 0 { 1 } else { f(n - 1) + 1 } }").last(), Some(&false));
    // A caller. The function is asked about every argument, not only about this one.
    assert_eq!(check("f", "(n:u8)->u8 ensures { r => r == 0 } { down(n) }"), good);
    assert_eq!(check("f", "()->u8 { deep(0) }"), [false]);
    assert_eq!(check("f", "()->u8 { false_step(3) }"), [false]);
    assert_eq!(check("f", "(n:u8)->bool ensures { r => r == (n & 1 == 0) } { even(n) }"), good);
    // A function in a clause is read whole.
    assert_eq!(check("f", "(n:u8)->u8 requires n < 100 ensures { r => r < 200 } { held(n) }"), good);
    assert_eq!(check("f", "(n:u8)->u8 ensures { r => r < 200 } { held(n) }"), [false, false]);
}

/// What stands before a `?` has run when it leaves, so its traps count. Each case traps in the VM of Blood 0.0.25.
#[test]
fn traps_before_leaving() {
    let known = [("two", "fn two(a: u8, b: u8) -> u8 { a & b }"), ("P", "struct P { a: u8, b: u8 }"), ("P.with", "fn P.with(p: P, b: u8) -> u8 { p.a & b }")];
    let known: crate::blood::Known = known.iter().map(|(n, t)| (n.to_string(), Ok(t.to_string()))).collect();
    let check = |s: &str| {
        let mut known = known.clone();
        let f = loop {
            match crate::blood::read("f", &format!("fn f{s}"), &known) {
                Err(e) if e.is::<crate::blood::Needs>() => drop(known.insert(e.downcast::<crate::blood::Needs>().unwrap().0, Err("missing".into()))),
                other => break other.unwrap_or_else(|e| panic!("{s}: {e:#}")),
            }
        };
        lower(&f).unwrap().claims[0].cert.as_ref().unwrap_or_else(|e| panic!("{s}: {e:#}")).answer.is_ok()
    };
    for (kind, body) in [
        ("u8", ".Some((n + 1) & x?)"),
        ("u8", ".Some(two(n + 1, x?))"),
        ("u8", ".Some(two(two(n + 1, 3), x?))"),
        ("u8", ".Some((n + 1).wrapping_add(x?))"),
        ("u8", ".Some(std.num.max(n + 1, x?))"),
        ("(u8, u8)", ".Some((n + 1, x?))"),
        ("P", ".Some(P { a: n + 1, b: x? })"),
        ("u8", ".Some(P { a: n + 1, b: 1 }.with(x?))"),
        ("str", ".Some(\"${n + 1} ${x?}\")"),
    ] {
        let whole = |limit: &str| format!("(x: Option<u8>, n: u8) -> Option<{kind}> requires x is .None{limit} {{ {body} }}");
        assert!(!check(&whole("")), "{body}");
        assert!(check(&whole(" && n < 255")), "{body}");
    }
    // What stands after it never runs.
    assert!(check("(x: Option<u8>, n: u8) -> Option<u8> requires x is .None { .Some(x? & (n + 1)) }"));
}

#[test]
fn writes() {
    let known = [
        ("P", "struct P { a: u8, v: Vec<u8> }"),
        ("add", "fn add(mut v: Vec<u8>, x: u8) -> u8 { v.push(x)\n 7 }"),
        ("bump", "fn bump(mut n: u8) requires n < 255 { n += 1 }"),
        ("cut", "fn cut(mut v: Vec<u8>) -> u8 { v.clear()\n 7 }"),
        ("next", "fn next(mut i: u64) -> u8 { i = 1\n 7 }"),
        ("two", "fn two(a: u8, b: u8) -> Vec<u8> { [a, b] }"),
    ];
    let known: crate::blood::Known = known.iter().map(|(n, t)| (n.to_string(), Ok(t.to_string()))).collect();
    let read = |s: &str| {
        let mut known = known.clone();
        loop {
            match crate::blood::settle("f", &format!("fn f{s}"), &known) {
                Err(e) if e.is::<crate::blood::Needs>() => {
                    let name = e.downcast::<crate::blood::Needs>().unwrap().0;
                    let why = if name == "Vec.filled" { "Blood takes it for std.Vec.filled" } else { "missing" };
                    known.insert(name, Err(why.into()));
                }
                other => return other,
            }
        }
    };
    let check = |s: &str| {
        let f = read(s).unwrap_or_else(|e| panic!("{s}: {e:#}"));
        lower(&f)
            .unwrap_or_else(|e| panic!("{s}: {e:#}"))
            .claims
            .iter()
            .map(|c| c.cert.as_ref().unwrap_or_else(|e| panic!("{s}: {e:#}")).answer.is_ok())
            .collect::<Vec<_>>()
    };
    let good = [true, true];
    for yes in [
        "let v: Vec<u8> = []\n v.len() == 0 && v.is_empty()",
        "let v = [n, 2]\n v.len() == 2 && v[0] == n && v[1] == 2",
        "let v: Vec<u8> = [1, 2]\n v[1] = n\n v[0] == 1 && v[1] == n",
        "let v: Vec<u8> = [1, 2]\n v.push(n)\n v[2] == n && v[0] == 1 && v.len() == 3",
        "let v: Vec<u8> = [1, 2, 3]\n v.truncate(7)\n let a = v.len()\n v.truncate(1)\n let b = v.len()\n v.clear()\n a == 3 && b == 1 && v.is_empty()",
        // An element beyond a shorter length doesn't come back.
        "let v: Vec<u8> = [1, 2, 3]\n v.truncate(1)\n v.push(n)\n v[1] == n && v.len() == 2",
        "let v: Vec<u8> = [1]\n v[0] = add(mut v, n)\n v.len() == 2 && v[0] == 7 && v[1] == n",
        "let v: Vec<u8> = [1]\n v.push(add(mut v, n))\n v.len() == 3 && v[1] == n && v[2] == 7",
        "let v: Vec<u8> = [1, 2]\n let i: u64 = 0\n v[i] = next(mut i)\n v[0] == 7 && v[1] == 2 && i == 1",
        "let v: Vec<u8> = [1, 2]\n bump(mut v[1])\n v[0] == 1 && v[1] == 3",
        "let v: Vec<P> = [P { a: n, v: [] }]\n v[0].a = 5\n v[0].v.push(n)\n v[0].v[0] |= 0\n v[0].a == 5 && v[0].v.len() == 1 && v[0].v[0] == n",
        "let v: Vec<Vec<u8>> = [[1], [2]]\n v[1] = [n, 8]\n v[0].push(3)\n v[1][0] == n && v[0].len() == 2 && v[0][0] == 1",
        "let v = Vec.filled(3, n)\n let w: Vec<u8> = Vec.filled(2, 0)\n v[2] == n && v.len() == 3 && w[1] == 0",
        "let v: Vec<u8> = [1]\n let old = v.clone()\n v[0] = n\n old[0] == 1",
        "let v: Vec<u8> = []\n if n > 4 { v.push(n) } else { v.push(9)\n v.push(8) }\n v[0] > 4 && (v.len() == 1) == (n > 4)",
        "let v = [n]\n let w = [1, n]\n let x = if n < 9 { v } else { w }\n x[x.len() - 1] == n",
        "let v = two(n, 4)\n v.len() == 2 && v[0] == n",
        "let o: Option<Vec<u8>> = if n == 0 { .None } else { .Some([n]) }\n if o is .Some(v) { v[0] == n } else { n == 0 }",
    ] {
        assert_eq!(check(&format!("(n: u8) -> bool ensures {{ r => r }} {{ {yes} }}")), good, "{yes}");
    }
    // Parameters, with any other element left as it is.
    assert_eq!(
        check(
            "(mut v:Vec<u8>, i:u64, k:u64)->u8 requires i < v.len() && k < v.len() && i != k ensures { r => v[k] == r && v[i] == 9 } { let old = v[k]\n v[i] = 9\n old }"
        ),
        good
    );
    assert_eq!(check("(mut v:Vec<u8>, x:u8) ensures { _ => v.len() > 0 && v[v.len() - 1] == x } { v.push(x) }"), good);
    assert_eq!(
        check("(v:Vec<u8>, i:u64)->Vec<u8> requires i < v.len() ensures { r => r.len() == v.len() && r[i] == 0 } { let w = v.clone()\n w[i] = 0\n w }"),
        good
    );
    for no in [
        "let v: Vec<u8> = []\n v[0]",
        "let v: Vec<u8> = [1]\n v[1] = 2\n 1",
        "let v: Vec<u8> = [1]\n v[n.to_u64()] += 2\n 1",
        "let v: Vec<u8> = [1]\n v[0] = cut(mut v)\n 1",
        "let v: Vec<u8> = [1, 2]\n v.truncate(1)\n v[1]",
        "let v: Vec<Vec<u8>> = [[1]]\n v[1].push(2)\n 1",
        "let v: Vec<u8> = [255]\n v[0] += 1\n 1",
        "let v = Vec.filled(n.to_u64(), 1u8)\n v[0]",
        "let v = [n + 1]\n 1",
    ] {
        assert_eq!(check(&format!("(n: u8) -> u8 {{ {no} }}")), [false], "{no}");
    }
    // Before a `?` leaves: the index and the elements have run, but nobody has asked yet whether the index is inside.
    for (body, safe) in [
        ("v[9] = x?", true),
        ("w[9][0] = x?", true),
        ("v[n.to_u64() - 1] = x?", false),
        ("w[9].push(x?)", false),
        ("v.push(x?)", true),
        ("let l = [n - 1, x?]", false),
        ("let l = Vec.filled(n.to_u64() - 1, x?)", false),
    ] {
        let s = format!(
            "(x: Option<u8>, n: u8) -> Option<u8> requires x is .None && n == 0 {{ let v: Vec<u8> = [1]\n let w: Vec<Vec<u8>> = [[1]]\n {body}\n return .None }}"
        );
        assert_eq!(check(&s), [safe], "{body}");
    }
    // Loops that fill a sequence.
    for yes in [
        "(mut v:Vec<u8>) ensures { _ => true } { let i: u64 = 0\n while i < v.len() { v[i] = 0\n i += 1 } }",
        "(n:u64)->Vec<u8> ensures { r => r.len() == n } { let v: Vec<u8> = []\n for i in 0..n { v.push(1) }\n v }",
        "(mut v:Vec<u8>) ensures { _ => v.is_empty() } { while !v.is_empty() { v.truncate(v.len() - 1) } }",
    ] {
        assert_eq!(check(yes), good, "{yes}");
    }
    for bad in ["(v:Vec<u8>)->u8 { let w = []\n 1 }", "()->Vec<u8> { [1, 300] }", "()->u8 { [1, true]\n 1 }"] {
        assert!(read(bad).is_err(), "{bad}");
    }
}

#[test]
fn alternatives_with_names() {
    let known = [("E", "enum E { A(u8, u8), B(u8, u8), C(u8), D }"), ("make", "fn make(n: u8) -> E { if n > 3 { .A(n, 1) } else { .C(n) } }")];
    let known: crate::blood::Known = known.iter().map(|(n, t)| (n.to_string(), Ok(t.to_string()))).collect();
    let read = |s: &str| {
        let mut known = known.clone();
        loop {
            match crate::blood::read("f", &format!("fn f{s}"), &known) {
                Err(e) if e.is::<crate::blood::Needs>() => drop(known.insert(e.downcast::<crate::blood::Needs>().unwrap().0, Err("missing".into()))),
                other => return other,
            }
        }
    };
    for (s, expected) in [
        ("(e:E)->u8 ensures { r => !(e is .B(a, b)) || r == b & 3 } { match e { .A(x, y) | .B(y, x) => x & 3, .C(x) => x, .D => 0 } }", [true, true]),
        ("(e:E)->u8 ensures { r => !(e is .B(a, b)) || r == a } { match e { .A(x, y) | .B(y, x) => x, .C(x) => x, .D => 0 } }", [true, false]),
        // The first alternative that fits counts.
        (
            "(a:Option<u8>, b:Option<u8>)->u8 ensures { r => !(a is .Some(x)) || r == x } { match (a, b) { (.Some(x), _) | (_, .Some(x)) => x, _ => 0 } }",
            [true, true],
        ),
        (
            "(a:Option<u8>, b:Option<u8>)->u8 ensures { r => !(b is .Some(x)) || r == x } { match (a, b) { (.Some(x), _) | (_, .Some(x)) => x, _ => 0 } }",
            [true, false],
        ),
        // A value that isn't a place, and a name with another type outside.
        ("(n:u8)->u8 ensures { r => r == n } { let x = true\n if make(n) is .A(x, _) | .C(x) && x < 9 { return x }\n if x { n } else { 0 } }", [true, true]),
        ("(e:E)->u8 ensures { r => r > 0 } { let .A(x, _) | .C(x) = e else { return 9 }\n if x == 0 { 1 } else { x } }", [true, true]),
    ] {
        let f = read(s).unwrap_or_else(|e| panic!("{s}: {e:#}"));
        let found = lower(&f).unwrap().claims.iter().map(|c| c.cert.as_ref().unwrap_or_else(|e| panic!("{s}: {e:#}")).answer.is_ok()).collect::<Vec<_>>();
        assert_eq!(found, expected, "{s}");
    }
    for bad in ["(e:E)->u8 { match e { .A(x, y) | .C(x) => x, _ => 0 } }", "(a:Option<u8>, b:Option<u16>)->bool { (a, b) is (.Some(x), _) | (_, .Some(x)) }"] {
        assert!(read(bad).is_err(), "{bad}");
    }
}

#[test]
fn a_clause_for_the_calls_that_return() {
    let known = [("Bad", "struct Bad { n: u8 }"), ("P", "struct P { a: u8, b: u8 }")];
    let known: crate::blood::Known = known.iter().map(|(n, t)| (n.to_string(), Ok(t.to_string()))).collect();
    let check = |s: &str| {
        let mut known = known.clone();
        let f = loop {
            match crate::blood::settle("f", &format!("fn f{s}"), &known) {
                Err(e) if e.is::<crate::blood::Needs>() => drop(known.insert(e.downcast::<crate::blood::Needs>().unwrap().0, Err("missing".into()))),
                other => break other.unwrap_or_else(|e| panic!("{s}: {e:#}")),
            }
        };
        let m = lower_with(&f, true).unwrap();
        let c = m.claims.last().unwrap();
        assert_eq!(c.id, "returned_f");
        let proved = c.cert.as_ref().unwrap().answer.is_ok();
        (proved, c.returned.iter().map(|(n, v)| format!("{n}={v}")).collect::<Vec<_>>().join(" "))
    };
    let yes = (true, String::new());
    let no = |s: &str| (false, s.to_owned());
    assert_eq!(check("(n:u8)->u8 ensures { r => r > n } { n + 1 }"), yes);
    assert_eq!(check("(n:u8)->u8 ensures { r => r != 10 } { n + 1 }"), no("result=10"));
    // Only admitted inputs count.
    assert_eq!(check("(n:u8)->u8 requires n != 9 ensures { r => r != 10 } { n + 1 }"), yes);
    assert_eq!(check("(v:[u8], i:u64)->u8 ensures { r => r != 7 } { v[i] }"), no("result=7"));
    assert_eq!(check("(v:[u8], i:u64)->u8 ensures { r => i < v.len() } { v[i] }"), yes);
    assert_eq!(check("(mut p:P, n:u8) requires n == 4 ensures { _ => p.a != 5 } { p = P { a: n + 1, b: 2 } }"), no("after p.a=5 after p.b=2"));
    // A failure is no normal return.
    assert_eq!(check("(n:u8)->u8 fails { Bad } ensures { r => r > 3 } { if n < 4 { fail Bad { n } }\n n }"), yes);
    assert_eq!(
        check("(n:u8)->u8 fails { Bad } ensures { r => r > 4 } { if n < 4 { fail Bad { n } }\n if n > 4 { return n }\n n }"),
        no("result=.Ok result.Ok.0=4")
    );
}

/// Values from arms that leave, change something or loop. The VM of Blood 0.0.25 gives the same results.
#[test]
fn values_with_several_paths() {
    let known = [
        ("bump", "fn bump(mut n: u8) -> bool requires n < 200 { n += 1\n n > 2 }"),
        ("down", "fn down(n: u8) -> u8 ensures { r => r == 0 } { let i = n\n while i > 0 { i -= 1 }\n i }"),
        ("Bad", "struct Bad { n: u8 }"),
        ("Two", "struct Two { v: Vec<u8>, n: u8 }"),
        ("LOW", "const LOW: u8 = 3"),
        ("low", "const low: u8 = 4"),
        ("WIDE", "const WIDE: u64 = 3"),
        ("few", "fn few(n: u8) -> u8 fails { Bad } ensures { r => r < 9 && r == n } { if n >= 9 { fail Bad { n } }\n n }"),
    ];
    let known: crate::blood::Known = known.iter().map(|(n, t)| (n.to_string(), Ok(t.to_string()))).collect();
    let read = |s: &str| {
        let mut known = known.clone();
        loop {
            match crate::blood::settle("f", &format!("fn f{s}"), &known) {
                Err(e) if e.is::<crate::blood::Needs>() => drop(known.insert(e.downcast::<crate::blood::Needs>().unwrap().0, Err("missing".into()))),
                other => return other,
            }
        }
    };
    let check = |s: &str| {
        let f = read(s).unwrap_or_else(|e| panic!("{s}: {e:#}"));
        lower(&f).unwrap_or_else(|e| panic!("{s}: {e:#}")).claims.iter().map(|c| c.cert.as_ref().is_ok_and(|c| c.answer.is_ok())).collect::<Vec<_>>()
    };
    let arms = |then: &str| {
        format!(
            "(o:Option<u8>, m:u8)->u8 requires m < 9 && (!(o is .Some(x)) || x < 9) ensures {{ r => {then} }} {{ let n = m\n let r = if n == 0 {{ return 77 }} else if bump(mut n) {{ n * 10 }} else {{ match o {{ .Some(x) => {{ n += x\n n }}, .None => return 88 }} }}\n r + n }}"
        )
    };
    let also = |then: &str| {
        format!(
            "(m:u8, b:bool)->u8 requires m < 9 ensures {{ n => {then} }} {{ let n = m\n if b && bump(mut n) {{ n += 100 }}\n if b || bump(mut n) {{ n += 20 }}\n n }}"
        )
    };
    let good = [true, true];
    for yes in [
        arms("(m != 0 || r == 77) && (m < 2 || r == (m + 1) * 10 + m + 1) && !(m == 1 && o is .None && r != 88)"),
        also("(!(m == 2 && b) || n == 123) && (!(m == 1 && b) || n == 22) && (!(m == 1 && !b) || n == 2) && (!(m == 2 && !b) || n == 23)"),
        // The other arm must not run.
        "(o:Option<u8>, b:bool)->Option<u8> ensures { r => b || r is .Some(a) && a == 6 } { let r = 5u8\n r = if b { o? } else { 6 }\n return .Some(r) }"
            .into(),
        "(o:Option<u8>, b:bool)->Option<bool> ensures { r => b || r is .Some(a) && !a } { let r = b && o? > 3\n return .Some(r) }".into(),
        "(o:Option<u8>, b:bool)->Option<bool> ensures { r => !b || r is .Some(a) && a } { let r = b || o? > 3\n return .Some(r) }".into(),
        // A literal takes its type from the other arm, in both orders.
        "(o:Option<u8>, b:bool)->Option<u8> ensures { r => b || r is .Some(a) && a == 0 } { let r = if !b { 0 } else { o? }\n return .Some(r) }".into(),
        "(o:Option<(u8, u8)>)->u8 ensures { r => !(o is .None) || r == 3 } { let (a, b) = match o { .Some(p) => p, .None => return 3 }\n a & b }".into(),
        "(n:u8)->u8 fails { Bad } ensures { r => r < 9 } { let r = if n > 100 { few(n - 100)? } else { 4 }\n r }".into(),
        "(n:u8)->u8 ensures { r => r == 0 } { let r = if n > 100 { down(n) } else { 0 }\n r }".into(),
        "(n:u8, b:bool)->bool ensures { r => r == b } { let r = b && down(n) == 0\n r }".into(),
        // Loops with a value.
        "(v:[u8])->bool ensures { r => r || v.len() > 0 } { let same = for x in v { if x != 1 { break false } } else { true }\n same }".into(),
        "(v:[u8])->u8 ensures { r => r != 1 } { for x in v { if x != 1 { break x } } else { 9 } }".into(),
        "(v:[u8])->u8 ensures { r => r == 1 || r == 2 } { let r = 0u8\n for x in v { if x != 1 { r = 1\n break } } else { r = 2 }\n r }".into(),
        "(n:u8)->u8 ensures { r => r > 5 } { let i = n\n let r = loop { if i > 5 { break i }\n i += 1 }\n r }".into(),
        "(v:[u8], n:u8)->u8 ensures { r => r < 3 } { let r = if n == 0 { for x in v { if x == 3 { break 1 } } else { 2 } } else { 0u8 }\n r }".into(),
        "(o:Option<u8>)->u8 requires !(o is .Some(x)) || x < 9 ensures { r => (o is .None) == (r == 99) } { let x = o ?? { return 99 }\n x + 1 }".into(),
        "(o:Option<u8>, m:u8)->u8 requires m < 9 && (!(o is .Some(x)) || x < 9) ensures { r => !(o is .None) && r < 18 || r == 101 + m && m > 1 || r == 51 + m && m < 2 } { let n = m\n let x = o ?? (if bump(mut n) { 100 } else { 50 })\n x + n }".into(),
        "(v:[Option<u8>])->u8 ensures { r => true } { let r = 0u8\n for o in v { let x = o ?? { continue }\n if x < 9 { r = x } }\n r }".into(),
        "(o:Option<u8>, c:bool)->u8 requires !(o is .Some(x)) || x < 9 ensures { r => (!c || o is .None || r >= 7 && r % 8 != 6) && (c || r == 17 || r == 4) && !(c && o is .None && r != 37) } { let r = 1u8\n let z = 7u8\n match o { .Some(z) => if c { r = z }, .None => if c { r = 3 } else { return 4 } }\n r * 10 + z }".replace(" && r % 8 != 6", ""),
        "(a:Option<u8>, b:Option<u8>)->u8 ensures { r => a is .None && r == 5 || !(a is .None) && (r == 0 || !(b is .None)) } { let r = 0u8\n loop { let (x, y) = match a { .Some(x) => match b { .Some(y) => (x, y), _ => { break } }, _ => { r = 5\n break } }\n r = x & y\n break }\n r }".into(),
        // The condition of an arm runs only if its pattern fits.
        "(o:Option<u8>, n:u8)->u8 requires n > 0 && !(o is .Some(x) && x == 0) ensures { r => o is .None || r == 1 || r == 2 } { match o { .Some(x) if x - 1 < 5 && down(x) == 0 => 1, .Some(_) => 2, _ => 3 } }".into(),
        "(o:Option<u8>, n:u8)->u8 ensures { r => (r == 3) == (o is .None) } { match o { .Some(x) if x > n && down(x - n) == 0 => 1, .Some(_) => 2, _ => 3 } }".into(),
        // A write to the name of an element reaches the sequence at once.
        // A constant in a pattern is compared. A new name in lower case is not.
        "(x:u8, p:(u8, u8))->u8 ensures { r => (r == 1) == (x == 3) && (r != 2 || p.1 == 3) } { match x { LOW => 1, _ => match p { (_, LOW) => 2, _ => 4 } } }".into(),
        "(x:u8)->u8 ensures { r => r == x } { match x { low => low } }".into(),
        "(v:Vec<u8>)->u64 ensures { r => r == v.len() } { let w = v\n for x in mut w { x = 1 }\n w.len() }".into(),
        "(mut t:Two)->u8 ensures { r => t.n == 3 && (r == 0 || r > 5) } { t.n = 3\n for x in mut t.v { x = x & 7\n if x > 5 { return x }\n x += 1 }\n 0 }".into(),
    ] {
        assert_eq!(check(&yes), good, "{yes}");
    }
    for (no, safe) in [
        (arms("r != 88"), true),
        (also("n != 123"), true),
        ("(o:Option<u8>, b:bool)->Option<u8> ensures { r => r is .Some(_) } { let r = if b { o? } else { 6 }\n return .Some(r) }".into(), true),
        ("(n:u8, b:bool)->u8 ensures { r => true } { let r = if b { return 1 } else { n + 1 }\n r }".into(), false),
        ("(n:u8, b:bool)->u8 ensures { r => true } { let m = n\n if b && bump(mut m) { return 1 }\n m }".into(), false),
        ("(v:[u8])->bool ensures { r => r } { let same = for x in v { if x != 1 { break false } } else { true }\n same }".into(), true),
        ("(mut v:Vec<u8>) requires v.len() > 0 && v[0] == 3 ensures { _ => v[0] == 3 } { for x in mut v { x = 1 } }".into(), true),
        ("(mut v:Vec<u8>) ensures { _ => true } { for x in mut v { x += 1 } }".into(), false),
        ("(v:[u8])->u8 ensures { r => r != 9 } { for x in v { if x != 1 { break x } } else { 9 } }".into(), true),
        ("(o:Option<u8>)->u8 ensures { r => r != 99 } { let x = o ?? { return 99 }\n if x < 99 { x } else { 0 } }".into(), true),
        ("(o:Option<u8>, n:u8)->u8 ensures { r => r > 0 } { let x = (n + 1) & (o ?? { return 1 })\n x }".into(), false),
        ("(o:Option<u8>, n:u8)->u8 ensures { r => true } { match o { .Some(x) if down(x - n) == 0 => 1, .Some(_) => 2, _ => 3 } }".into(), false),
    ] {
        assert_eq!(check(&no)[0], safe, "{no}");
        assert!(!check(&no)[1], "{no}");
    }
    for bad in [
        "(b:bool, o:Option<u8>)->u8 { let r = if b { 1 } else { return 2 }\n 3 }",
        "(v:[u8])->u8 { for x in v { break x }\n 3 }",
        "(x:u8)->u8 { match x { WIDE => 1, _ => 2 } }",
        "(x:u8)->u8 { match x { NONE => 1, _ => 2 } }",
        // Blood wants an `else` here.
        "(v:[u8])->u8 { let r = for x in v { break x }\n r }",
    ] {
        assert!(read(bad).is_err(), "{bad}");
    }
}

/// What the library gives is any value of the type. The VM of Blood 0.0.25 traps in the same places.
#[test]
fn results_of_the_library() {
    let known = [
        ("sum", "fn sum(v: [u8]) -> u8 { let r: u8 = 0\n for x in v { r = r ^ x }\n r }"),
        ("first", "fn first(m: Map<u8, u8>, k: u8) -> u8 ensures { r => r > 0 } { let x = m.lookup(k) ?? 1\n if x == 0 { 7 } else { x } }"),
        ("P", "pub struct P { x: u8, y: u8 }"),
        ("Key", "@derive(Copy, Eq, Hash) pub enum Key { Zero, Of(u8) }"),
        ("Half", "@derive(Eq) pub enum Half { Zero, Of(u8) }"),
    ];
    let known: crate::blood::Known = known.iter().map(|(n, t)| (n.to_string(), Ok(t.to_string()))).collect();
    let read = |s: &str| {
        let mut known = known.clone();
        loop {
            match crate::blood::settle("f", &format!("fn f{s}"), &known) {
                Err(e) if e.is::<crate::blood::Needs>() => drop(known.insert(e.downcast::<crate::blood::Needs>().unwrap().0, Err("missing".into()))),
                other => return other,
            }
        }
    };
    let check = |s: &str| {
        let f = read(s).unwrap_or_else(|e| panic!("{s}: {e:#}"));
        lower(&f).unwrap_or_else(|e| panic!("{s}: {e:#}")).claims.iter().map(|c| c.cert.as_ref().is_ok_and(|c| c.answer.is_ok())).collect::<Vec<_>>()
    };
    for yes in [
        "(m:Map<u8,u8>, k:u8)->u8 ensures { r => r > 0 } { match m.lookup(k) { .Some(x) if x > 3 => x, _ => 1 } }",
        "(mut m:Map<Vec<u8>,u8>, k:Vec<u8>)->u8 ensures { r => r < 9 } { m.insert(k.clone(), 4)\n if m.is_empty() || m.contains(k) { m.clear()\n return 3 }\n if m.remove(k) is .Some(x) && x < 9 { return x }\n 8 }",
        "(m:Map<u8,u8>, k:u8)->u8 ensures { r => r > 0 } { first(m, k) }",
        "(v:Vec<u8>, a:u64, b:u64)->u64 requires a <= b && b <= v.len() ensures { r => r == b - a } { v[a..b].len() }",
        "(v:Vec<u8>, a:u64)->u64 requires a <= v.len() ensures { r => r == v.len() } { v[a..].len() + v[..a].len() }",
        "(v:Vec<u8>)->bool ensures { r => true } { if v.len() < 4 { return false }\n sum(v[1..3]) > 3 }",
        "(v:Vec<u8>, a:u64)->u64 requires v.len() >= 8 && a <= v.len() - 8 ensures { r => true } { std.bytes.load_u64_le(v, a) }",
        "(s:str)->u32 ensures { r => true } { if s.len() < 4 { 0 } else { 1 } }",
        "(n:u8)->u8 ensures { r => (r == 8) == (n == 0) && (n & 1 == 0 || r == 0) && (n != 8 || r == 3) } { n.trailing_zeros() }",
        "(n:u16)->u16 ensures { r => (r == 16) == (n == 0) && (n != 3 || r == 14) && (r == 0) == (n >= 32768) } { n.leading_zeros() }",
        "(n:u64)->bool ensures { r => true } { std.bigint.BigInt.from_u64(n).bit_len() > 3 }",
        "(mut v:Vec<P>) ensures { _ => true } { let n = v.len()\n v.sort_by { a, b => a.x < b.x }\n if n > 0 { v[n - 1].x = 1 } }",
        "(mut v:Vec<P>)->u64 requires v.len() < 5 ensures { r => r < 5 } { v.retain { p => p.x > p.y }\n v.len() }",
        "(m:Map<Key,u8>, k:u8)->bool ensures { r => true } { m.contains(.Of(k)) || m.lookup(.Zero) is .Some(_) }",
        "(a:u8, b:u8)->Ordering ensures { r => (r is .Less) == (a < b) && (r is .Equal) == (a == b) && (r is .Greater) == (a > b) } { a.cmp(b) }",
        "(a:str, b:Vec<u8>)->bool ensures { r => r } { let x = a == \"q\" && b != [3]\n x || true }",
        "(v:Vec<P>, i:u64)->u8 ensures { r => i < v.len() && r == v[i].x || i >= v.len() && r == 9 } { let p = v.get_view(i) ?? { return 9 }\n p.x }",
        "(v:Vec<u8>, i:u64)->bool ensures { r => r == (i < v.len()) } { !(v.get_cloned(i) is .None) }",
    ] {
        assert_eq!(check(yes), [true, true], "{yes}");
    }
    // Nothing here is refuted, since the value is unknown. But nothing is proved either.
    for (no, safe) in [
        ("(m:Map<u8,u8>, k:u8)->u8 ensures { r => r == 0 } { m.lookup(k) ?? 0 }", true),
        ("(m:Map<u8,u8>, k:u8)->bool ensures { r => r } { m.contains(k) == m.contains(k) }", true),
        ("(m:Map<u8,u8>, k:u8)->u8 ensures { r => true } { (m.lookup(k) ?? 0) + 1 }", false),
        ("(m:Map<u8,u8>, k:u8)->bool ensures { r => true } { m.contains(k + 1) }", false),
        ("(v:Vec<u8>, a:u64, b:u64)->u64 requires b <= v.len() ensures { r => true } { v[a..b].len() }", false),
        ("(v:Vec<u8>, a:u64, b:u64)->u64 requires a <= b ensures { r => true } { v[a..b].len() }", false),
        ("(v:Vec<u8>)->u8 ensures { r => true } { v[1..][0] }", false),
        ("(v:Vec<u8>, a:u64)->u64 requires a < v.len() ensures { r => true } { std.bytes.load_u64_le(v, a) }", false),
        ("(v:Vec<u8>, a:u64)->u64 requires v.len() >= 8 ensures { r => true } { std.bytes.load_u64_le(v, a) }", false),
        ("(mut v:Vec<P>) ensures { _ => true } { v.sort_by { a, b => a.x + 1 < b.x } }", false),
        ("(mut v:Vec<P>) requires v.len() > 0 ensures { _ => true } { v.retain { p => p.x > p.y }\n v[0].x = 1 }", false),
        ("(mut v:Vec<P>) requires v.len() > 0 && v[0].x == 3 ensures { _ => v[0].x == 3 } { v.sort_by { a, b => a.x < b.x } }", true),
    ] {
        assert_eq!(check(no)[0], safe, "{no}");
        assert!(!check(no)[1], "{no}");
    }
    let f = read("(m:Map<u8,u8>, k:u8)->u8 { m.lookup(k) ?? 0 }").unwrap();
    assert!(!f.plain() && f.loops[0].contains("lookup of Map<u8, u8>: Box takes any result of its type"), "{:?}", f.loops);
    for bad in [
        // Hashing and comparing a type of the package can run its own code.
        "(m:Map<P,u8>, k:P)->bool { m.contains(k) }",
        "(m:Map<Half,u8>)->bool { m.contains(.Zero) }",
        "(a:Vec<P>, b:Vec<P>)->bool { a == b }",
        "(a:u8)->u8 { a.cmp(3) + 1 }",
        "(m:Map<u8,u8>, k:u16)->bool { m.contains(k) }",
        "(m:Map<u8,u8>)->bool { m.contains() }",
        "(m:Map<u8,u8>, k:u8)->u8 { m.get(k) ?? 0 }",
        "(mut v:Vec<P>) { let n: u8 = 0\n v.retain { p => { n += 1\n p.x > n } } }",
        "(m:Map<u8,u8>)->bool ensures { r => m.is_empty() } { true }",
    ] {
        assert!(read(bad).is_err(), "{bad}");
    }
}

/// Everything here agrees with a test that passed in the VM.
#[test]
fn signed_integers() {
    let known = [
        ("LOW", "const LOW: i64 = -5"),
        ("K", "@derive(Copy, Eq)\npub struct K { left: i64 = 7, room: i32 = -1 }"),
        ("K.spend", "fn K.spend(mut k: K, n: u64) { k.left = k.left.wrapping_sub(std.num.min(n, 100).to_i64()) }"),
        ("wraps", "@overflow(wrap)\nfn wraps(a: i8, b: i8) -> i8 { a * b - 1 }"),
        ("Vec", ""),
    ];
    let known: crate::blood::Known = known.iter().map(|(n, t)| (n.to_string(), if t.is_empty() { Err("missing".into()) } else { Ok(t.to_string()) })).collect();
    let model = |s: &str| {
        let mut known = known.clone();
        loop {
            match crate::blood::read("f", &format!("fn f{s}"), &known) {
                Ok(f) => return lower(&f),
                Err(e) => match e.downcast::<crate::blood::Needs>() {
                    Ok(needs) => drop(known.insert(needs.0, Err("missing".into()))),
                    Err(e) => return Err(e),
                },
            }
        }
    };
    let check = |s: &str| {
        let m = model(s).unwrap_or_else(|e| panic!("{s}: {e:#}"));
        let show = |c: &Certificate| match &c.answer {
            Ok(_) => "ok".to_owned(),
            Err(v) => m.describe(v, &c.tables).into_iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" "),
        };
        m.claims.iter().map(|c| c.cert.as_ref().map_or("open".into(), show)).collect::<Vec<_>>()
    };
    for all in [
        "LOW == -5 && LOW < 0 && (K {}).room == -1 && K {} == K { left: 7, room: -1 }",
        "(-100i8) + -28 == -128 && (-100i8) - 28 == -128 && (-64i8) * 2 == -128 && -(127i8) == -127",
        "(-128i8).wrapping_sub(1) == 127 && (127i8).wrapping_add(1) == -128 && (-128i8).wrapping_mul(-1) == -128",
        "(-1i8) < 0 && !(0i8 < -1) && (-128i8) < 127 && (0i8) >= -1",
        "(-1i8).to_i32() == -1 && (-1i8).to_u32() == 4294967295 && (-1i8).to_u8() == 255 && (255u8).to_i8() == -1",
        "(511u32).to_i8() == -1 && (255u8).to_i32() == 255 && ((-1i8) & 3) == 3",
        "std.num.max(-1i64, 3) == 3 && std.num.min(-1i64, 3) == -1 && std.i64.MIN < 0 && std.i64.MAX.to_u64() == 9223372036854775807",
        "wraps(-128, 1) == 127",
        "std.i8.MIN == -128 && std.i8.MAX + -1 == 126",
    ] {
        assert_eq!(check(&format!("()->bool ensures {{ b => b }} {{ {all} }}")), ["ok", "ok"], "{all}");
    }
    for (s, first) in [
        ("(a:i8)->i8 { -a }", "a=-128"),
        ("(a:i8)->i8 requires a > 5 { a + 1 }", "a=127"),
        ("(a:i8)->i8 requires a < 5 { a - 1 }", "a=-128"),
        ("(a:i8)->i8 requires a < 64 { a * 2 }", "a=-128"),
        ("(a:i8)->i8 requires a < 64 && a >= -64 { a * 2 }", "ok"),
        ("(a:i64)->i64 { a * -1 }", "a=-9223372036854775808"),
        ("(a:i64)->i64 requires a >= -4611686018427387904 && a < 4611686018427387904 { a * 2 }", "ok"),
        ("(a:i64)->i64 requires a != std.i64.MIN { -1 * a }", "ok"),
        ("(a:i64)->i64 { 0 * (a + 1) }", "a=9223372036854775807"),
        ("(a:i64,b:i64)->i64 requires a >= -1024 && a <= 1024 && b >= -1024 && b <= 1024 { a * b }", "ok"),
        ("(a:i64,b:i64)->i64 requires a >= 0 && b >= 0 { a - b }", "ok"),
        ("(a:i64,b:i64)->i64 requires a >= 0 && b < 0 { a + b }", "ok"),
        ("(k:K)->i64 { let k = k\n k.left -= 1\n k.left }", "k.left=-9223372036854775808"),
        ("(k:K)->i64 { let k = k\n k.spend(18446744073709551615)\n k.left }", "ok"),
        ("(v:Vec<i32>)->i32 requires v.len() > 0 && v[0] < 0 { -(v[0] + 1) }", "ok"),
        ("(v:Vec<i64>)->i64 { let t: i64 = 0\n for x in v { t = t.wrapping_add(x) }\n t }", "ok"),
    ] {
        assert_eq!(check(s)[0], first, "{s}");
    }
    let product = check("(a:i64,b:i64)->i64 { a * b }");
    assert!(product[0].starts_with("a="), "{product:?}");
    // Both claims, with the sign in the counterexample.
    assert_eq!(check("(a:i32)->u32 ensures { r => r != 4294967295 } { a.to_u32() }"), ["ok", "a=-1"]);
    for bad in [
        "()->i8 { 128 }",
        "()->i8 { -129 }",
        "()->u8 { -1 }",
        "(a:i64)->i64 { a / 3 }",
        "(a:i8)->i8 { a >> 1 }",
        "(a:i8,b:u8)->bool { a == b }",
        "(a:u8)->u8 { -a }",
        "(a:i8,b:i16)->bool { a < b }",
    ] {
        assert!(model(bad).is_err(), "{bad}");
    }
}

/// Each length and each trap agrees with a test that passed in the VM.
#[test]
fn library_values() {
    let known = [
        ("P", "pub struct P { a: u8, v: Vec<u8> }"),
        ("K", "pub struct K { cells: Vec<u32>, n: u64, seen: [u32; 16] }"),
        ("M", "pub struct M { m: Map<u32, P> }"),
        ("A", "pub struct A { hits: std.sync.Atomic<u64> }"),
        ("D", "pub struct D { ids: Vec<u32> = [3, 4], names: Vec<Vec<u32>> = [[]], near: Vec<u8> = Vec.filled(9, 1) }"),
        ("down", "fn down(n: u8) -> u8 { let n = n\n while n > 0 { n -= 1 }\n n }"),
        ("low", "fn low(n: u8) -> u8 requires n > 3 { let n = n\n while n > 0 { n -= 1 }\n n }"),
        ("never", "fn never(n: u8) -> u8 ensures { r => r != r } { let n = n\n loop { n = 0 }\n n }"),
    ];
    let mut known: crate::blood::Known = known.iter().map(|(n, t)| (n.to_string(), Ok(t.to_string()))).collect();
    known.insert("Vec.filled".into(), Err("Blood takes it for std.Vec.filled".into()));
    let model = |s: &str| {
        let mut known = known.clone();
        loop {
            match crate::blood::read("f", &format!("fn f{s}"), &known) {
                Ok(f) => return lower(&f),
                Err(e) => match e.downcast::<crate::blood::Needs>() {
                    Ok(needs) => drop(known.insert(needs.0, Err("missing".into()))),
                    Err(e) => return Err(e),
                },
            }
        }
    };
    let safe = |s: &str| {
        let m = model(s).unwrap_or_else(|e| panic!("{s}: {e:#}"));
        m.claims.iter().map(|c| c.cert.as_ref().is_ok_and(|c| c.answer.is_ok())).collect::<Vec<_>>()
    };
    let load = "std.simd.u32x8.load_slice";
    for (s, want) in [
        ("(v:Vec<u8>,k:u8)->bool { v.any { x => x == k } }".to_owned(), true),
        ("(v:[u8],k:u8)->bool { v.all { x => x < k } }".into(), true),
        ("(v:Vec<u8>)->bool { v.any { x => x + 1 == 2 } }".into(), false),
        ("(v:Vec<u8>)->bool { v.any { x => x < 255 && x + 1 == 2 } }".into(), true),
        (format!("(xs:[u32],at:u64)->simd8 requires xs.len() >= 8 && at <= xs.len() - 8 {{ {load}(xs, at) }}").replace("simd8", "std.simd.u32x8"), true),
        (format!("(xs:[u32],at:u64)->u32 requires at < 1000 && at + 7 <= xs.len() {{ std.simd.u32x8.to_array({load}(xs, at))[7] }}"), false),
        (format!("(xs:[u32],at:u64)->u32 requires at < 1000 && at + 7 < xs.len() {{ std.simd.u32x8.to_array({load}(xs, at))[7] }}"), true),
        (format!("(xs:[u32;16])->u32 {{ ({load}(xs[0..16], 8) == {load}(xs[0..8], 0)).bitmask() }}"), true),
        (format!("(xs:[u32;16])->u32 {{ ({load}(xs[0..16], 9) == {load}(xs[0..8], 0)).bitmask() }}"), false),
        ("(k:K,at:u64) requires at <= 4 && k.cells.len() >= 12 { let k = k\n std.simd.u32x8.splat(7).store_slice(mut k.cells[0..12], at) }".into(), true),
        ("(k:K,at:u64) requires at <= 5 && k.cells.len() >= 12 { let k = k\n std.simd.u32x8.splat(7).store_slice(mut k.cells[0..12], at) }".into(), false),
        // The length stays, so a later index is inside too.
        ("(k:K)->u32 requires k.cells.len() == 12 { let k = k\n std.simd.u32x8.splat(7).store_slice(mut k.cells, 4)\n k.cells[11] }".into(), true),
        ("(k:K)->u32 { let k = k\n std.simd.u32x8.splat(7).store_slice(mut k.seen[0..16], 8)\n k.seen[15] }".into(), true),
        ("(p:P)->P { p.clone() }".into(), true),
        ("(m:M)->bool { let m = m\n m.m.insert(1, P { a: 1, v: [] })\n m.m.lookup(2) is .Some(p) && !m.m.is_empty() }".into(), true),
        ("(n:u64)->A { A { hits: std.sync.Atomic.new(n) } }".into(), true),
        ("()->D { D {} }".into(), true),
        ("()->u64 { D {}.ids[1].to_u64() + D {}.names.len() + D {}.near.len() }".into(), true),
        ("()->u32 { D {}.ids[2] }".into(), false),
        ("(a:simd<u32, 8>)->simd<u32, 8> { a ^ a }".into(), true),
        ("(v:Vec<u32>)->u32 requires v.len() > 3 { let v = v\n v.reverse()\n v.sort()\n v.reserve(9)\n v[3] }".into(), true),
        ("(v:Vec<u32>)->u32 requires v.len() > 3 { let v = v\n v.reverse()\n v[4] }".into(), false),
        // A call of a function with a loop, where it may not run.
        ("(n:u8)->bool { n > 3 && down(n) == 0 }".into(), true),
        ("(n:u8)->bool { n > 3 && low(n) == 0 }".into(), true),
        ("(n:u8)->bool { n > 2 && low(n) == 0 }".into(), false),
        ("(v:Vec<u8>)->bool { v.any { x => down(x) == 0 } }".into(), true),
        ("(v:Vec<u8>)->bool { v.any { x => low(x) == 0 } }".into(), false),
    ] {
        assert_eq!(safe(&s)[0], want, "{s}");
    }
    // Its clause is false for each result. So nothing may rest on it where the call may not run.
    for s in ["(v:Vec<u8>)->u8 { v.any { x => never(x) == 0 }\n 1 / 0 }", "(n:u8)->u8 { n > 3 && never(n) == 0\n 1 / 0 }"] {
        assert!(!model(s).is_ok_and(|m| m.claims[0].cert.as_ref().is_ok_and(|c| c.answer.is_ok())), "{s}");
    }
    // What a vector holds isn't known, nor what the place holds after a store.
    for s in [
        format!("(xs:[u32;8])->u32 ensures {{ r => r == 0 }} {{ ({load}(xs[0..8], 0) == {load}(xs[0..8], 0)).bitmask() }}"),
        "(k:K)->u32 ensures { r => r == k.cells[0] } requires k.cells.len() == 8 { let k = k\n std.simd.u32x8.splat(7).store_slice(mut k.cells, 0)\n k.cells[0] }".into(),
        "(v:Vec<u8>)->bool ensures { b => b } { v.all { x => x < 3 } }".into(),
    ] {
        assert!(!model(&s).is_ok_and(|m| m.claims[1].cert.as_ref().is_ok_and(|c| c.answer.is_ok())), "{s}");
    }
    for bad in [
        "(xs:[u8])->std.simd.u32x8 { std.simd.u32x8.load_slice(xs, 0) }",
        "(xs:[u32])->std.simd.u32x7 { std.simd.u32x7.load_slice(xs, 0) }",
        "(a:std.simd.u32x8)->std.simd.u32x8 { a + a }",
        "(a:std.simd.u32x8)->u32 { a.bitmask() }",
        "(a:std.simd.u32x8,b:std.simd.u8x32)->u32 { (a == b).bitmask() }",
        "(v:Vec<u8>)->bool { let n: u8 = 0\n v.any { x => { n = x\n true } } }",
    ] {
        assert!(model(bad).is_err(), "{bad}");
    }
}

/// By a divisor that isn't a power of two, Box knows the range of the result, and that zero traps.
#[test]
fn quotients() {
    let known: crate::blood::Known = [("SIZE", "const SIZE: u64 = 1000 / 3")].iter().map(|(n, t)| (n.to_string(), Ok(t.to_string()))).collect();
    let model = |s: &str| {
        let mut known = known.clone();
        loop {
            match crate::blood::settle("f", &format!("fn f{s}"), &known) {
                Ok(f) => return lower(&f),
                Err(e) => match e.downcast::<crate::blood::Needs>() {
                    Ok(needs) => drop(known.insert(needs.0, Err("missing".into()))),
                    Err(e) => return Err(e),
                },
            }
        }
    };
    for (s, want) in [
        ("(a:u64,b:u64)->u64 { a / b }", false),
        ("(a:u64,b:u64)->u64 requires b != 0 { a / b }", true),
        ("(a:u64)->u64 { a / 3 }", true),
        ("(a:u64)->u64 { a / 0 }", false),
        ("(v:Vec<u8>,i:u64)->u8 requires v.len() > 0 { v[i % v.len()] }", true),
        ("(v:Vec<u8>,i:u64)->u8 requires v.len() > 0 { v[i / v.len()] }", false),
        ("(v:Vec<u8>,i:u64)->u8 requires i < v.len() { v[i / 3] }", true),
        ("(v:Vec<u8>)->u8 requires v.len() == 334 { v[SIZE] }", true),
        ("(a:u32)->u32 { a / 10 * 10 }", true),
        ("(a:u32)->u32 { a / 10 * 11 }", false),
        ("(a:u32,b:u32)->u32 requires b > 0 { let a = a\n a %= b\n b - a }", true),
    ] {
        let m = model(s).unwrap_or_else(|e| panic!("{s}: {e:#}"));
        assert_eq!(m.claims[0].cert.as_ref().is_ok_and(|c| c.answer.is_ok()), want, "{s}");
    }
    for (s, want) in [
        ("(a:u32,b:u32)->u32 requires b > 0 ensures { r => r <= a } { a % b }", true),
        ("(a:u32,b:u32)->u32 requires a < b ensures { r => r == a } { a % b }", true),
        ("(a:u32,b:u32)->u32 requires a < b ensures { r => r == 0 } { a / b }", true),
        ("(a:u32,b:u32)->u32 requires b > 0 ensures { r => r < a } { a % b }", false),
        ("(a:u32,b:u32)->u32 requires a <= b && b > 0 ensures { r => r == 0 } { a / b }", false),
    ] {
        let m = model(s).unwrap_or_else(|e| panic!("{s}: {e:#}"));
        assert_eq!(proved(&m), want, "{s}");
    }
    // Two quotients are two unknown values, so this stays open.
    let same = model("(a:u64)->bool ensures { b => b } { a / 3 == a / 3 }").unwrap();
    assert!(!same.claims[1].cert.as_ref().is_ok_and(|c| c.answer.is_ok()));
    // Box may not assume a condition of which it knows less than its value.
    for bad in ["(a:u64)->u64 requires a / 3 == 1 { a }", "(a:u64)->u64 ensures { r => r / 3 == 1 } { a }"] {
        assert!(!model(bad).is_ok_and(|m| m.claims.iter().any(|c| c.cert.as_ref().is_ok_and(|c| c.answer.is_ok()))), "{bad}");
    }
}

/// `saturating_add` and `saturating_sub` of unsigned words do what the code of Blood's library does, and never trap.
#[test]
fn saturating_words() {
    let model = |s: &str| {
        let mut known = crate::blood::Known::new();
        loop {
            match crate::blood::read("f", &format!("fn f{s}"), &known) {
                Ok(f) => return lower(&f),
                Err(e) => match e.downcast::<crate::blood::Needs>() {
                    // Not of the package: Blood takes the name for one of its library.
                    Ok(needs) => drop(known.insert(needs.0, Err("missing".into()))),
                    Err(e) => return Err(e),
                },
            }
        }
    };
    let proved = |s: &str| {
        let m = model(s).unwrap_or_else(|e| panic!("{s}: {e:#}"));
        m.claims.iter().map(|c| c.cert.as_ref().is_ok_and(|c| c.answer.is_ok())).collect::<Vec<_>>()
    };
    for (s, want) in [
        ("(want:u64,have:u64)->u64 ensures { r => r <= want } { want.saturating_sub(have) }", true),
        // The difference in the clause runs only where the result isn't 0, and there it can't trap.
        ("(a:u64,b:u64)->u64 ensures { r => r == 0 || r == a - b } { a.saturating_sub(b) }", true),
        ("(a:u32,b:u32)->u32 ensures { r => a > b && r == a - b || a <= b && r == 0 } { std.u32.saturating_sub(a, b) }", true),
        ("(a:u32,b:u32)->u32 requires a >= b ensures { r => r + b == a } { a.saturating_sub(b) }", true),
        ("(a:u8,b:u8)->u8 ensures { r => r >= a && r >= b } { a.saturating_add(b) }", true),
        ("(a:u16,b:u16)->u16 ensures { r => r == 65535 || r == a + b } { std.u16.saturating_add(a, b) }", true),
        ("(a:u64,b:u64)->u64 requires a < 9 && b < 9 ensures { r => r == a + b } { std.u64.saturating_add(a, b) }", true),
        ("(a:u32)->u32 ensures { r => r == 4294967295 } { a.saturating_add(4294967295 - a) }", true),
        // Wrong for a second number of 0, and for a sum that fits.
        ("(a:u64,b:u64)->u64 ensures { r => r < a } { a.saturating_sub(b) }", false),
        ("(a:u64,b:u64)->u64 ensures { r => r == a - b } { a.saturating_sub(b) }", false),
        ("(a:u8,b:u8)->u8 ensures { r => r > a } { a.saturating_add(b) }", false),
        ("(a:u8,b:u8)->u8 ensures { r => r == 255 } { a.saturating_add(b) }", false),
    ] {
        let found = proved(s);
        assert_eq!((found.len(), found.last().copied()), (2, Some(want)), "{s}: {found:?}");
    }
    // Nothing traps in them, whatever the numbers. The plain operators do.
    assert_eq!(proved("(a:u64,b:u64)->u64 { a.saturating_sub(b).saturating_add(a) }"), [true]);
    assert_eq!(proved("(a:u64,b:u64)->u64 { a - b }"), [false]);
    // Blood's library has no `saturating_sub` for the two short words, and Box has no model of the signed ones.
    for s in ["(a:u8,b:u8)->u8 { a.saturating_sub(b) }", "(a:u16,b:u16)->u16 { std.u16.saturating_sub(a, b) }", "(a:i32,b:i32)->i32 { a.saturating_sub(b) }"] {
        assert!(model(s).is_err(), "{s}");
    }
}

/// `@export` gives a function a name for code in C. Blood runs the same body, so Box asks the same of it.
#[test]
fn exported_functions() {
    let callee = "@export(\"box_sum\")\npub fn sum(a: u32, b: u32) -> u32 requires a <= 100 && b <= 100 { a + b }";
    let model = |s: &str| {
        let mut known: crate::blood::Known = [("sum".to_owned(), Ok(callee.to_owned()))].into();
        loop {
            match crate::blood::read("f", s, &known) {
                Ok(f) => return lower(&f).map(|m| (f, m)),
                Err(e) => match e.downcast::<crate::blood::Needs>() {
                    // Not of the package: Blood takes the name for one of its library.
                    Ok(needs) => drop(known.insert(needs.0, Err("missing".into()))),
                    Err(e) => return Err(e),
                },
            }
        }
    };
    // A second search in one run can find another proof of the same goal, so the texts of the proofs aren't compared.
    let answers = |m: &Model| {
        m.claims.iter().map(|c| (c.id.clone(), c.text.clone(), c.cert.as_ref().map(|c| c.answer.is_ok()).map_err(|e| e.to_string()))).collect::<Vec<_>>()
    };
    let proved = |m: &Model| m.claims.iter().map(|c| c.cert.as_ref().is_ok_and(|c| c.answer.is_ok())).collect::<Vec<_>>();
    for (s, want) in [
        ("fn f(a: u32, b: u32) -> u32 requires a <= 100 && b <= 100 ensures { r => r >= a } { a + b }", vec![true, true]),
        // It says more than is true: with `b == 0` the sum is `a`.
        ("fn f(a: u32, b: u32) -> u32 requires a <= 100 && b <= 100 ensures { r => r > a } { a + b }", vec![true, false]),
        // Nothing says that `b` is small.
        ("fn f(a: u32, b: u32) -> u32 requires a <= 100 { a + b }", vec![false]),
        ("fn f(s: [u8], i: u64) -> u8 { if i < s.len() { s[i] } else { 0 } }", vec![true]),
        ("fn f(s: [u8], i: u64) -> u8 { s[i] }", vec![false]),
        ("fn f(mut n: u32) -> bool ensures { r => n <= 10 || !r } { if n < 10 { n += 1\n true } else { false } }", vec![true, true]),
        ("fn f(on: bool, x: i32) -> i32 requires x < 100 ensures { r => r <= 100 } { if on { x + 1 } else { 0 } }", vec![true, true]),
        ("fn f(mut out: [u8], x: u8) requires out.len() > 0 { out[0] = x }", vec![true]),
        // Another exported function can call it, and has to keep its `requires` as any caller in Blood.
        ("fn f(a: u32, b: u32) -> u32 requires a <= 100 && b <= 100 { sum(a, b) }", vec![true]),
        ("fn f(a: u32, b: u32) -> u32 requires a <= 100 { sum(a, b) }", vec![false]),
    ] {
        let (plain, plainly) = model(&format!("pub {s}")).unwrap_or_else(|e| panic!("{s}: {e:#}"));
        let (exported, m) = model(&format!("@export(\"box_f\")\npub {s}")).unwrap_or_else(|e| panic!("exported {s}: {e:#}"));
        assert_eq!((plain.exported, exported.exported.as_deref()), (None, Some("\"box_f\"")), "{s}");
        // What the kernels are asked is the same, word for word, and so are the answers.
        assert!((&plainly.code, &plainly.goals, &plainly.params, &plainly.quant) == (&m.code, &m.goals, &m.params, &m.quant), "{s}");
        assert_eq!(answers(&plainly), answers(&m), "{s}");
        assert_eq!(proved(&m), want, "{s}");
        assert_eq!((plain.signature, plain.requires), (exported.signature, exported.requires), "{s}");
    }
    // A pointer that mustn't be null, a string of C and a record are checked or changed at the border, and a byte from C
    // needn't be a `bool`. The body doesn't say what happens there, so Box doesn't read these.
    for (s, why) in [
        ("fn f(p: std.ffi.Ptr<u8>, a: u32) -> u32 { a }", "unsupported type of p in an exported function"),
        ("fn f(a: u32, name: std.ffi.CStr) -> u32 { a }", "unsupported type of name in an exported function"),
        ("fn f(p: Option<std.ffi.Ptr<u8>>, a: u32) -> u32 { a }", "unsupported type of p in an exported function"),
        ("fn f(flags: [bool]) -> u64 { flags.len() }", "unsupported type of flags in an exported function"),
        ("fn f(rows: [[u8]]) -> u64 { rows.len() }", "unsupported type of rows in an exported function"),
        ("fn f(pair: (u32, u32)) -> u32 { pair.0 }", "unsupported type of pair in an exported function"),
        ("fn f(a: u32) -> (u32, u32) { (a, a) }", "unsupported result of an exported function"),
        ("fn f(a: u32) -> std.ffi.Ptr<u8> { std.ffi.Ptr.null() }", "unsupported result of an exported function"),
    ] {
        let found = model(&format!("@export(\"box_f\")\npub {s}")).err().map(|e| format!("{e:#}")).unwrap_or_default();
        assert!(found.contains(why), "{s}: {found}");
    }
    // Without the attribute the same parameters are no reason to stop.
    for s in ["fn f(flags: [bool]) -> u64 { flags.len() }", "fn f(pair: (u32, u32)) -> u32 { pair.0 }", "fn f(a: u32) -> (u32, u32) { (a, a) }"] {
        assert!(model(&format!("pub {s}")).is_ok(), "{s}");
    }
    // Only this attribute in this form is known. Another one for C code still stops Box.
    for s in [
        "@export(box_f)\npub fn f(a: u32) -> u32 { a }",
        "@export()\npub fn f(a: u32) -> u32 { a }",
        "@export(\"box_f\", \"box_g\")\npub fn f(a: u32) -> u32 { a }",
        "@export(\"box_f\")\n@export(\"box_g\")\npub fn f(a: u32) -> u32 { a }",
        "@exported(\"box_f\")\npub fn f(a: u32) -> u32 { a }",
        "@c_fn\npub fn f(a: u32) -> u32 { a }",
        "@c_fn(signal_safe: true)\npub fn f(a: u32) -> u32 { a }",
    ] {
        assert!(model(s).is_err(), "{s}");
    }
    // It can stand beside the attributes that Box knows.
    assert!(
        model("@inline(never)\n@export(\"box_f\")\n@overflow(wrap)\npub fn f(a: u32) -> u32 { a + 1 }")
            .is_ok_and(|(f, m)| f.exported.is_some() && proved(&m) == [true])
    );
}

/// Each case agrees with a test that passed in the VM.
#[test]
fn deferred_blocks() {
    let known = [
        ("K", "pub struct K { n: u64, log: u64 }"),
        ("Bad", "pub struct Bad { at: u64 }"),
        ("end", "fn end(mut k: K, tag: u64) requires tag < 10 { k.log = ((k.log & 255) << 4) | tag\n k.n = k.n.wrapping_add(1) }"),
        ("failing", "fn failing(mut k: K, b: bool) -> u64 fails { Bad } { defer { end(mut k, 1) }\n if b { fail Bad { at: k.n } }\n 3 }"),
    ];
    let known: crate::blood::Known = known.iter().map(|(n, t)| (n.to_string(), Ok(t.to_string()))).collect();
    let model = |s: &str| {
        let mut known = known.clone();
        loop {
            match crate::blood::read("f", &format!("fn f{s}"), &known) {
                Ok(f) => return lower(&f),
                Err(e) => match e.downcast::<crate::blood::Needs>() {
                    Ok(needs) => drop(known.insert(needs.0, Err("missing".into()))),
                    Err(e) => return Err(e),
                },
            }
        }
    };
    let given = "requires k.n == 0 && k.log == 0";
    for (s, want) in [
        // After the result, and before the clause.
        (format!("(mut k:K)->u64 {given} ensures {{ r => r == 0 && k.n == 1 }} {{ defer {{ end(mut k, 1) }}\n k.n }}"), [true, true]),
        ("(mut k:K)->u64 ensures { r => r == k.n } { defer { end(mut k, 1) }\n k.n }".into(), [true, false]),
        // On each way out, but not before the statement.
        (
            format!(
                "(mut k:K,b:bool)->u64 {given} ensures {{ r => k.n == if b {{ 1 }} else {{ 6 }} && r == if b {{ 10 }} else {{ 5 }} }} {{ defer {{ end(mut k, 1) }}\n if b {{ return k.n + 10 }}\n k.n += 5\n k.n }}"
            ),
            [true, true],
        ),
        (
            format!(
                "(mut k:K,b:bool)->u64 {given} ensures {{ r => k.n == if b {{ 0 }} else {{ 1 }} }} {{ if b {{ return 7 }}\n defer {{ end(mut k, 1) }}\n 8 }}"
            ),
            [true, true],
        ),
        // The last one first.
        (format!("(mut k:K)->u64 {given} ensures {{ r => k.log == 0x21 }} {{ defer {{ end(mut k, 1) }}\n defer {{ end(mut k, 2) }}\n 0 }}"), [true, true]),
        // It reads what a local holds at the end, and no later name.
        (
            format!("(mut k:K)->u64 {given} ensures {{ r => k.log == 5 }} {{ let t: u64 = 1\n defer {{ end(mut k, t) }}\n t = 5\n let t: u64 = 7\n t }}"),
            [true, true],
        ),
        ("(mut k:K,t:u64)->u64 { defer { end(mut k, t) }\n 0 }".into(), [false, true]),
        ("(mut k:K,t:u64)->u64 { defer { k.n = t + 1 }\n if t == 18446744073709551615 { t = 0 }\n 0 }".replace("{ defer", "{ let t = t\n defer"), [true, true]),
        // A turn of a loop can leave too.
        ("(mut k:K,n:u8)->u64 ensures { r => k.n == 9 } { defer { k.n = 9 }\n for i in 0..n { if i == 3 { return 1 } }\n 0 }".into(), [true, true]),
    ] {
        let m = model(&s).unwrap_or_else(|e| panic!("{s}: {e:#}"));
        let found = m.claims.iter().map(|c| c.cert.as_ref().is_ok_and(|c| c.answer.is_ok())).collect::<Vec<_>>();
        assert_eq!(found, want[..m.claims.len()], "{s}");
    }
    // A failure runs it too, also one that comes through `?`.
    let s = format!(
        "(mut k:K,b:bool)->u64 fails {{ Bad }} {given} ensures {{ r => k.log == 0x19 }} {{ defer {{ end(mut k, 9) }}\n let x = failing(mut k, b)?\n x + 1 }}"
    );
    let m = model(&s).unwrap_or_else(|e| panic!("{s}: {e:#}"));
    assert!(m.claims.iter().all(|c| c.cert.as_ref().is_ok_and(|c| c.answer.is_ok())), "{s}");
    for bad in [
        "(mut k:K)->u64 { if k.n == 0 { defer { end(mut k, 1) }\n k.log = 3 }\n k.n }",
        "(mut k:K,n:u8)->u64 { for i in 0..n { defer { end(mut k, 1) }\n k.log = 3 }\n k.n }",
        "(mut k:K)->u64 { defer { if k.n > 1 { k.n = 0 } }\n k.n }",
    ] {
        assert!(model(bad).is_err(), "{bad}");
    }
}

/// An arm inside an expression can change something and fail. Each case agrees with a test that passed in the VM.
#[test]
fn effects_of_an_arm() {
    let known = [
        ("P", "pub struct P { at: u32 }"),
        ("K", "pub struct K { n: u32 }"),
        ("step", "fn step(mut k: K, a: u32) -> u32 fails { P } requires k.n < 100 && a < 100 { k.n += 1\n if a == 9 { fail P { at: k.n } }\n a * 2 }"),
        ("f", "fn f(mut k: K, a: u32) -> (u32, u32, u32) fails { P } requires k.n < 100 && a < 100 { (k.n, if a == 0 { 7 } else { step(mut k, a)? }, k.n) }"),
        ("turns", "fn turns(mut k: K, a: u32) -> u32 { for i in 0..a { k.n = i }\n a }"),
    ];
    let known: crate::blood::Known = known.iter().map(|(n, t)| (n.to_string(), Ok(t.to_string()))).collect();
    let safe = |s: &str| {
        let mut known = known.clone();
        let m = loop {
            match crate::blood::read("g", &format!("fn g{s}"), &known) {
                Ok(f) => break lower(&f).unwrap_or_else(|e| panic!("{s}: {e:#}")),
                Err(e) => match e.downcast::<crate::blood::Needs>() {
                    Ok(needs) => drop(known.insert(needs.0, Err("missing".into()))),
                    Err(e) => panic!("{s}: {e:#}"),
                },
            }
        };
        m.claims.iter().map(|c| c.cert.as_ref().is_ok_and(|c| c.answer.is_ok())).collect::<Vec<_>>()
    };
    for (s, want) in [
        // Without the effect if the other arm runs, and with it otherwise.
        (
            "(mut k:K,a:u32)->u32 fails { P } requires k.n == 1 && a < 9 ensures { r => k.n == if a == 0 { 1 } else { 2 } && r == if a == 0 { 7 } else { a * 2 } } { let v = f(mut k, a)?\n v.1 }",
            vec![true, true],
        ),
        (
            "(mut k:K,a:u32)->u32 fails { P } requires k.n == 1 && a < 9 ensures { r => r == if a == 0 { 0x101 } else { 0x201 } } { let v = f(mut k, a)?\n v.0 | (v.2 << 8) }",
            vec![true, true],
        ),
        ("(mut k:K,a:u32)->u32 fails { P } { 1 + if a == 0 { 7 } else { step(mut k, a)? } }", vec![false]),
        // What the clause of the call asks, it asks only where the call runs.
        ("(mut k:K,a:u32)->u32 fails { P } { 1 + if a >= 100 || k.n >= 100 { 7 } else { step(mut k, a)? } }", vec![true]),
        ("(mut k:K,a:u32)->u32 { 1 + if a > 5 { 7 } else { turns(mut k, a) & 1 } }", vec![true]),
        (
            "(mut k:K,a:u32)->u32 ensures { r => r == if a == 3 { 9 } else { 5 } } { if a == 3 { return 9 }; if a > 7 { k.n = 1 } else { k.n = 2 }; 5 }",
            vec![true, true],
        ),
        ("(mut k:K,a:u32) ensures { r => k.n == 4 } { match a { 0 => { k.n = 4 }, _ => { k.n = 4 } }; }", vec![true, true]),
    ] {
        assert_eq!(safe(s), want, "{s}");
    }
}

/// A proof that is too large with the code of each call in it can hold with the code checked once for any arguments.
#[test]
fn calls_apart() {
    let known = [
        // Too much for a decision diagram, and safe for all arguments.
        (
            "mix",
            "fn mix(a: u64, b: u64) -> u64 { let x = (a ^ (b >> 13)).wrapping_add(b ^ (a >> 17))\n let y = (x ^ (a << 9)).wrapping_add(b ^ (x >> 11))\n y ^ (y >> 29) }",
        ),
        ("part", "fn part(a: u64, b: u64) -> u64 ensures { r => r < 8 } { mix(a, b) & 7 }"),
        ("low", "fn low(a: u64) -> u64 { a & 7 }"),
        ("bad", "fn bad(a: u64, b: u64) -> u64 { mix(a, b) + 1 }"),
        ("need", "fn need(a: u64, b: u64) -> u64 requires b < 8 { (mix(a, b) & 7) + b }"),
    ];
    let known: crate::blood::Known = known.iter().map(|(n, t)| (n.to_string(), Ok(t.to_string()))).collect();
    let answers = |s: &str| {
        let mut known = known.clone();
        let f = loop {
            match crate::blood::settle("f", &format!("fn f{s}"), &known) {
                Ok(f) => break f,
                Err(e) => match e.downcast::<crate::blood::Needs>() {
                    Ok(needs) => drop(known.insert(needs.0, Err("missing".into()))),
                    Err(e) => panic!("{s}: {e:#}"),
                },
            }
        };
        let m = lower(&f).unwrap_or_else(|e| panic!("{s}: {e:#}"));
        let one = |c: &Claim| match &c.cert {
            Ok(c) if c.answer.is_ok() => "proved",
            Ok(_) => "refuted",
            Err(_) => "open",
        };
        (m.claims.iter().map(one).collect::<Vec<_>>(), f.loops)
    };
    let (found, notes) = answers("(v:Vec<u8>,a:u64)->u8 requires v.len() == 8 { v[part(mix(a, a), a)] }");
    assert_eq!(found, ["proved"]);
    assert!(notes.iter().any(|n| n.starts_with("part: Box takes the call by its contract")), "{notes:?}");
    for (s, want) in [
        ("(v:Vec<u8>,a:u64)->u8 requires v.len() == 7 { v[part(mix(a, a), a)] }", "open"),
        ("(a:u64)->u64 { need(mix(a, a), mix(a, 3) & 7) }", "proved"),
        ("(a:u64)->u64 { need(mix(a, a), mix(a, 3) & 15) }", "open"),
        ("(a:u64)->u64 { bad(mix(a, a), a) }", "open"),
        // Nobody calls it with these arguments, but nothing says so.
        ("(a:u64)->u64 { if a == 3 && a == 4 { bad(mix(a, a), a) } else { mix(a, a) } }", "proved"),
    ] {
        assert_eq!(answers(s).0, [want], "{s}");
    }
    // A plain counterexample stays one.
    let (found, notes) = answers("(a:u64)->u64 { low(a) + a + 1 }");
    assert!(found == ["refuted"] && notes.is_empty(), "{found:?} {notes:?}");
}

/// Each written part once made the text of the whole value twice as long.
#[test]
fn many_written_parts_stay_small() {
    let fields = |say: &dyn Fn(usize) -> String, by: &str| (0..40).map(say).collect::<Vec<_>>().join(by);
    let known = crate::blood::Known::from([
        ("K".to_owned(), Ok(format!("pub struct K {{ {}, z: u32 }}", fields(&|i| format!("a{i}: u32"), ", ")))),
        ("fill".to_owned(), Ok(format!("fn fill(mut k: K, n: u32) {{ for i in 0..n {{ {} }} }}", fields(&|i| format!("k.a{i} = i"), "\n ")))),
    ]);
    let ask = move || {
        let f = crate::blood::read(
            "f",
            "fn f(mut k: K, n: u32) -> u32 requires k.z == 5 ensures { r => r == 5 } { for i in 0..n { fill(mut k, i) }\n k.z }",
            &known,
        );
        sure(&lower(&f.unwrap()).unwrap())
    };
    // The program has a large stack too.
    assert_eq!(std::thread::Builder::new().stack_size(1 << 28).spawn(ask).unwrap().join().unwrap(), Some(true));
}

/// Blood wants a function instead of a closure in a clause. One that looks at each element is a condition on all of them.
/// A chain through two tables, as in a proof checker with terms of its own. The proof needs that the tests in the code and in the
/// clauses are the same, and nothing about the numbers in them.
#[test]
fn a_chain_through_two_tables() {
    let known = |also: &str| {
        let known = [
            ("N", "@derive(Copy)\npub enum N { App(u32, u32), Leaf(u32) }".to_owned()),
            ("S", "pub struct S { rows: Vec<N> }".into()),
            ("K", "pub struct K { base: u32, nodes: Vec<N> }".into()),
            ("K.there", "fn K.there(k: K, s: S, t: u32) -> bool { if t < k.base { t.to_u64() < s.rows.len() } else { t.wrapping_sub(k.base).to_u64() < k.nodes.len() } }".into()),
            ("S.wired", "fn S.wired(s: S, k: K) -> bool { for n in s.rows { if n is .App(f, _) && !k.there(s, f) { return false } }\n true }".into()),
            ("K.wired", format!("fn K.wired(k: K, s: S) -> bool {{ for n in k.nodes {{ if n is .App(f, _) && !k.there(s, f){also} {{ return false }} }}\n true }}")),
            ("K.at", "fn K.at(k: K, s: S, t: u32) -> N { if t < k.base { s.rows[t.to_u64()] } else { k.nodes[(t - k.base).to_u64()] } }".into()),
        ];
        known.into_iter().map(|(n, t)| (n.to_string(), Ok(t))).collect::<crate::blood::Known>()
    };
    let check = |also: &str, asks: &str, next: &str| {
        let mut known = known(also);
        let text = format!("fn f(k: K, s: S, t: u32) -> u32 requires {asks} {{ let h = t\n while k.at(s, h) is .App(f, a) {{ h = {next} }}\n h }}");
        let f = loop {
            match crate::blood::settle("f", &text, &known) {
                Ok(f) => break f,
                Err(e) => drop(known.insert(e.downcast::<crate::blood::Needs>().unwrap().0, Err("missing".into()))),
            }
        };
        sure(&lower(&f).unwrap()) == Some(true)
    };
    let all = "s.wired(k) && k.wired(s) && k.there(s, t)";
    assert!(check("", all, "f"));
    // The other part of an application may lead anywhere, and so may each of the three without its condition.
    assert!(!check("", all, "a"));
    assert!(!check("", "k.wired(s) && k.there(s, t)", "f"));
    assert!(!check("", "s.wired(k) && k.there(s, t)", "f"));
    assert!(!check("", "s.wired(k) && k.wired(s)", "f"));
    assert!(!check(" && f > 9", all, "f"));
}

#[test]
fn conditions_on_every_element() {
    let known = [
        ("within", "fn within(xs: [u32], n: u64) -> bool { for x in xs { if x.to_u64() >= n { return false } }\n true }"),
        ("Row", "pub struct Row { next: u32, tag: u8 }"),
        ("S", "pub struct S { rows: Vec<Row>, hits: u32 }"),
        ("linked", "fn linked(s: S) -> bool { for r in s.rows { if r.tag == 1 && r.next.to_u64() >= s.rows.len() { return false } }\n true }"),
        (
            "S.next",
            "fn S.next(s: S, i: u32) -> u32 requires linked(s) && i.to_u64() < s.rows.len() { if s.rows[i.to_u64()].tag == 1 { s.rows[i.to_u64()].next } else { i } }",
        ),
        ("pick", "fn pick(v: [u32], w: [u8], i: u64) -> u8 requires i < v.len() && within(v, w.len()) { w[v[i].to_u64()] }"),
        ("sum", "fn sum(xs: [u32]) -> bool { let n: u32 = 0\n for x in xs { if x > n { return false } }\n true }"),
        ("traps", "fn traps(xs: [u32], n: u32) -> bool { for x in xs { if x + 1 > n { return false } }\n true }"),
        ("small", "fn small(n: u32) -> Vec<u32> ensures { r => r.len() == 2 && within(r, 10) } { [3, n & 7] }"),
        ("large", "fn large(n: u32) -> Vec<u32> ensures { r => r.len() == 2 && within(r, 10) } { [3, n & 15] }"),
        ("set", "fn set(mut xs: Vec<u32>, i: u64, n: u32) requires n < 10 && within(xs, 10) && i < xs.len() ensures { _ => within(xs, 10) } { xs[i] = n }"),
        (
            "early",
            "fn early(mut xs: Vec<u32>, i: u64, n: u32) requires within(xs, 10) && i < xs.len() ensures { _ => within(xs, 10) } { xs[i] = 3\n if n > 9 { xs[i] = n\n return }\n xs[i] = 4 }",
        ),
        (
            "walk",
            "fn walk(s: S, i: u32) -> u32 requires linked(s) && i.to_u64() < s.rows.len() { if s.rows[i.to_u64()].tag == 1 { walk(s, s.rows[i.to_u64()].next) } else { i } }",
        ),
        ("some", "fn some(xs: [u32], n: u64) -> bool { for x in xs { if x.to_u64() >= n { return true } }\n false }"),
    ];
    let known: crate::blood::Known = known.iter().map(|(n, t)| (n.to_string(), Ok(t.to_string()))).collect();
    let check = |s: &str| {
        let mut known = known.clone();
        let f = loop {
            match crate::blood::settle("f", &format!("fn f{s}"), &known) {
                Ok(f) => break f,
                Err(e) => match e.downcast::<crate::blood::Needs>() {
                    Ok(needs) => drop(known.insert(needs.0, Err("missing".into()))),
                    Err(e) => return Err(format!("{e:#}")),
                },
            }
        };
        let model = lower(&f).map_err(|e| format!("{e:#}"))?;
        let why = model.claims.iter().filter_map(|c| c.cert.as_ref().err()).map(|e| format!("{e:#}")).collect::<Vec<_>>().join("; ");
        Ok((sure(&model) == Some(true), format!("{}\n{why}", f.loops.join("\n"))))
    };
    for good in [
        "(v:[u32], w:[u8], i:u64)->u8 requires i < v.len() && within(v, w.len()) { w[v[i].to_u64()] }",
        "(v:[u32], w:[u8], i:u64)->u8 requires i < v.len() && (i > 3 || within(v, w.len())) { if i > 3 { 0 } else { w[v[i].to_u64()] } }",
        "(v:[u32], w:[u8], i:u64)->u8 requires i < v.len() && within(v, w.len()) { pick(v, w, i) }",
        // Two steps along the elements.
        "(s:S, i:u32)->u32 requires linked(s) && i.to_u64() < s.rows.len() { let j = s.next(i)\n j }",
        "(v:[u32], w:[u8])->u8 requires within(v, w.len()) { let t: u8 = 0\n for x in v { t = t ^ w[x.to_u64()] }\n t }",
        "(s:S, i:u32)->u32 requires linked(s) && i.to_u64() < s.rows.len() { let h = i\n while s.rows[h.to_u64()].tag == 1 { h = s.rows[h.to_u64()].next }\n h }",
        // The loop changes another part.
        "(mut s:S, i:u32)->u32 requires linked(s) && i.to_u64() < s.rows.len() { let h = i\n while s.rows[h.to_u64()].tag == 1 { h = s.rows[h.to_u64()].next\n s.hits = s.hits.wrapping_add(1) }\n h }",
        // An element that fits stands in the place of another one.
        "(mut v:Vec<u32>, w:[u8], i:u64)->u8 requires i < v.len() && within(v, w.len()) && w.len() > 7 { v[i] = 7\n pick(v, w, i) }",
        "(w:[u8])->u8 requires w.len() > 7 { let v: Vec<u32> = [7, 3]\n pick(v, w, 1) }",
        // What a call promises of each element of its result, or of what it changed.
        "(n:u32, w:[u8])->u8 requires w.len() == 10 { let v = small(n)\n w[v[1].to_u64()] }",
        "(n:u32, w:[u8])->u8 requires w.len() == 10 { let v = small(n)\n pick(v, w, 0) }",
        "(mut v:Vec<u32>, w:[u8], i:u64)->u8 requires w.len() == 10 && within(v, 10) && i < v.len() { set(mut v, i, 4)\n if i < v.len() { w[v[i].to_u64()] } else { 0 } }",
        "(s:S, i:u32)->u32 requires linked(s) && i.to_u64() < s.rows.len() { walk(s, i) }",
    ] {
        let (sure, loops) = check(good).unwrap_or_else(|e| panic!("{good}: {e}"));
        assert!(sure && loops.contains("every element"), "{good}\n{loops}");
    }
    for bad in [
        "(v:[u32], w:[u8], i:u64)->u8 requires within(v, w.len()) { w[v[i].to_u64()] }",
        "(v:[u32], w:[u8], i:u64)->u8 requires i < v.len() && within(v, w.len() + 1) { w[v[i].to_u64()] }",
        "(v:[u32], w:[u8], u:[u8], i:u64)->u8 requires i < v.len() && within(v, w.len()) { u[v[i].to_u64()] }",
        "(v:[u32], w:[u8], i:u64)->u8 requires i < v.len() && (i > 3 || within(v, w.len())) { w[v[i].to_u64()] }",
        "(v:[u32], w:[u8], i:u64)->u8 requires i < v.len() && !within(v, w.len()) { w[v[i].to_u64()] }",
        "(v:[u32], w:[u8], i:u64)->u8 requires i < v.len() && within(v, w.len()) == false { w[v[i].to_u64()] }",
        "(v:[u32], w:[u8], i:u64)->u8 requires i < v.len() && some(v, w.len()) { w[v[i].to_u64()] }",
        "(v:[u32], w:[u8], i:u64)->u8 requires i < v.len() && sum(v) { w[v[i].to_u64()] }",
        "(v:[u32], n:u32, i:u64)->u32 requires i < v.len() && traps(v, n) { v[i] + 1 }",
        // The caller has to show it for each element.
        "(v:[u32], w:[u8], i:u64)->u8 requires i < v.len() { pick(v, w, i) }",
        "(v:[u32], w:[u8], i:u64)->u8 requires i < v.len() && v[i].to_u64() < w.len() { pick(v, w, i) }",
        "(mut v:Vec<u32>, w:[u8], i:u64)->u8 requires i < v.len() && within(v, w.len()) { v[i] = 7\n pick(v, w, i) }",
        "(mut v:Vec<u32>, w:[u8], i:u64)->u8 requires i < v.len() && within(v, w.len()) { v.push(7)\n pick(v, w, i) }",
        "(w:[u8])->u8 requires w.len() > 3 { let v: Vec<u32> = [7, 3]\n pick(v, w, 1) }",
        "(s:S, i:u32)->u32 requires i.to_u64() < s.rows.len() { s.next(i) }",
        "(mut s:S, i:u32)->u32 requires linked(s) && i.to_u64() < s.rows.len() { s.rows[0].next = 9\n s.next(i) }",
        "(n:u32, w:[u8])->u8 requires w.len() == 10 { let v = large(n)\n w[v[1].to_u64()] }",
        "(n:u32, w:[u8])->u8 requires w.len() == 9 { let v = small(n)\n w[v[1].to_u64()] }",
        "(mut v:Vec<u32>, w:[u8], i:u64, n:u32)->u8 requires w.len() == 10 && within(v, 10) && i < v.len() { early(mut v, i, n)\n if i < v.len() { w[v[i].to_u64()] } else { 0 } }",
        "(s:S, i:u32)->u32 requires i.to_u64() < s.rows.len() { walk(s, i) }",
        "(v:Vec<u32>)->Vec<u32> ensures { r => within(r, 10) } { v }",
        // No input meets it.
        "(v:[u32])->u32 requires v.len() > 0 && within(v, 0) { v[0] / 0 }",
        // As a value it isn't known.
        "(v:[u32], w:[u8], i:u64)->u8 requires i < v.len() { if within(v, w.len()) { return 0 }\n w[v[i].to_u64()] }",
    ] {
        assert!(!check(bad).is_ok_and(|(sure, _)| sure), "{bad}");
    }
}

/// What the second round of guesses is for.
/// Only the written parts of a value are open in a loop. Whatever way a write takes, the claims after it have to notice.
#[test]
fn a_loop_opens_only_what_it_writes() {
    let known = [
        ("In", "@derive(Copy, Eq)\npub struct In { x: u32, y: u32 }"),
        ("K", "pub struct K { a: u32, b: u32, v: Vec<u32>, w: Vec<u32>, i: In }"),
        ("K.both", "fn K.both(mut k: K) { k.a = 1\n k.b = 9 }"),
        ("K.deep", "fn K.deep(mut k: K) { k.a = 1\n inner(mut k.i) }"),
        ("inner", "fn inner(mut i: In) { i.y = 9 }"),
        ("K.maybe", "fn K.maybe(mut k: K, t: bool) -> bool { if t { return false }\n k.b = 9\n true }"),
        ("K.turned", "fn K.turned(mut k: K, n: u32) { for i in 0..n { k.b = 9 } }"),
        ("K.partly", "fn K.partly(mut k: K, n: u32) { for i in 0..n { if i == 3 { return }\n k.a = i } }"),
        ("K.late", "fn K.late(mut k: K, n: u32) { for i in 0..n { if i == 3 { k.b = 9\n return }\n k.a = i } }"),
        ("K.far", "fn K.far(mut k: K, n: u32) { k.partly(n)\n k.late(n) }"),
        ("down", "fn down(mut k: K, n: u32) -> u32 { if n == 0 { return 0 }\n k.a = n\n down(mut k, n - 1) }"),
        ("worse", "fn worse(mut k: K, n: u32) -> u32 { if n == 0 { k.b = 9\n return 0 }\n k.a = n\n worse(mut k, n - 1) }"),
    ];
    let known: crate::blood::Known = known.iter().map(|(n, t)| (n.to_string(), Ok(t.to_string()))).collect();
    let check = |body: &str| {
        let text = format!(
            "fn f(mut k: K, n: u32) -> u32 requires k.b == 5 && k.i.y == 5 && k.v.len() == 5 && k.w.len() == 5 && k.w[0] == 5 ensures {{ r => r == 5 }} {{ {body} }}"
        );
        let mut known = known.clone();
        let f = loop {
            match crate::blood::read("f", &text, &known) {
                Ok(f) => break f,
                Err(e) => match e.downcast::<crate::blood::Needs>() {
                    Ok(needs) => drop(known.insert(needs.0, Err("missing".into()))),
                    // No claim is no wrong claim.
                    Err(e) => return (false, format!("{e:#}")),
                },
            }
        };
        (lower(&f).ok().and_then(|m| sure(&m)) == Some(true), f.loops.join("\n"))
    };
    for good in [
        "for i in 0..n { k.a = i }\n k.b",
        "for i in 0..n { k.i.x = i }\n k.i.y",
        "for i in 0..n { if k.v.len() > 0 { k.v[0] = i } }\n k.w[0]",
        "for i in 0..n { k.v.push(i) }\n k.w[0]",
        "for i in 0..n { for j in 0..n { k.a = j } }\n k.b",
        "for i in 0..n { inner(mut k.i) }\n k.b",
        "k.turned(n)\n k.a = 3\n k.i.y",
        "for i in 0..n { k.turned(i) }\n k.w[0]",
        "k.partly(n)\n k.b",
        "for i in 0..n { k.a = i\n k.partly(i) }\n k.w[0]",
        "k.a = down(mut k, n)\n k.b",
        "for i in 0..n { let t = k.a\n k.a = k.b\n k.b = k.a }\n k.w[0]",
        "for i in 0..n { if i == 3 { continue }\n k.a = i\n if i == 7 { break } }\n k.b",
    ] {
        let (sure, loops) = check(good);
        assert!(sure && loops.contains("writes only"), "{good}\n{loops}");
    }
    for bad in [
        "for i in 0..n { k.a = i\n k.b = 9 }\n k.b",
        "for i in 0..n { k.a = i\n if i == 3 { k.b = 9\n continue } }\n k.b",
        "for i in 0..n { if i == 3 { k.b = 9\n break }\n k.a = i }\n k.b",
        "for i in 0..n { k.a = i\n for j in 0..n { k.b = j } }\n k.b",
        "for i in 0..n { k.a = i\n k.both() }\n k.b",
        "for i in 0..n { k.b = k.a\n k.a = 9 }\n k.b",
        "for i in 0..n { k.a = i\n k.deep() }\n k.i.y",
        "for i in 0..n { k.i.x = i\n k.i = In { x: 1, y: 9 } }\n k.i.y",
        "for i in 0..n { k.i.x = i\n inner(mut k.i) }\n k.i.y",
        "for i in 0..n { k.a = i\n if k.maybe(i == 2) { continue } }\n k.b",
        "for i in 0..n { k.a = i\n if i > 3 && k.maybe(false) { continue } }\n k.b",
        "for i in 0..n { k.a = i\n k.turned(i) }\n k.b",
        "k.turned(n)\n k.b",
        "k.late(n)\n k.b",
        "k.far(n)\n k.b",
        "k.a = worse(mut k, n)\n k.b",
        "for i in 0..n { k.partly(i)\n if k.a == 3 { k.b = 9 } }\n k.b",
        "for i in 0..n { k.a = i\n k = K { a: 1, b: 9, v: [], w: [], i: k.i } }\n k.b",
        "for i in 0..n { k.v[0] = i\n k.w[0] = 9 }\n k.w[0]",
        "for i in 0..n { k.v[0] = i\n k.w = [9] }\n k.w[0]",
        "for i in 0..n { k.a = i\n for x in mut k.w { x = 9 } }\n k.w[0]",
        "let i = 0u32\n while i < n { k.a = i\n i += 1\n if i == 3 { k.b = 9 } }\n k.b",
        "loop { k.a = 1\n k.b = 9\n if n > 3 { break } }\n k.b",
    ] {
        // Some of these forms can be unsupported, but none may be proved.
        let (sure, loops) = check(bad);
        assert!(!sure, "{bad}\n{loops}");
    }
}

#[test]
fn more_guesses_about_loops() {
    let known = crate::blood::Known::from([("word".to_owned(), Ok("fn word(b: [u8], i: u64) -> u8 requires i < b.len() { b[i] }".to_owned()))]);
    let answer = |s: &str| {
        let mut known = known.clone();
        let f = loop {
            match crate::blood::settle("f", &format!("fn f{s}"), &known) {
                Ok(f) => break f,
                Err(e) => match e.downcast::<crate::blood::Needs>() {
                    Ok(needs) => drop(known.insert(needs.0, Err("missing".into()))),
                    Err(e) => panic!("{s}: {e:#}"),
                },
            }
        };
        (lower(&f).unwrap().claims[0].cert.as_ref().is_ok_and(|c| c.answer.is_ok()), f.loops)
    };
    for (s, want) in [
        // The step is larger than one.
        ("(b:[u8])->u8 { let n = b.len()\n let i: u64 = 0\n let h: u8 = 0\n while i + 8 < n { h = h ^ word(b, i + 7)\n i += 8 }\n h }", true),
        ("(b:[u8])->u8 { let n = b.len()\n let i: u64 = 0\n let h: u8 = 0\n while i + 8 < n { h = h ^ word(b, i + 9)\n i += 8 }\n h }", false),
        // A mask that stays bounds an index that wraps around.
        (
            "(v:Vec<u32>,h:u64)->u64 requires v.len() > 0 { let mask = v.len() - 1\n let i = h & mask\n loop { if v[i] == 0 { return i }\n i = i.wrapping_add(1) & mask } }",
            true,
        ),
        (
            "(v:Vec<u32>,h:u64)->u64 requires v.len() > 0 { let mask = v.len()\n let i = h & mask\n loop { if v[i] == 0 { return i }\n i = i.wrapping_add(1) & mask } }",
            false,
        ),
        (
            "(v:Vec<u32>,h:u64)->u64 requires v.len() > 0 { let mask = v.len() - 1\n let i = h\n loop { if v[i] == 0 { return i }\n i = i.wrapping_add(1) & mask } }",
            false,
        ),
    ] {
        let (found, loops) = answer(s);
        assert_eq!(found, want, "{s} {loops:?}");
    }
}

/// Blood 0.0.25 and 0.0.26 read the first of these differently, so Box takes only the second.
#[test]
fn a_constant_alone_in_a_pattern() {
    let mut known =
        crate::blood::Known::from([("P".to_owned(), Ok("struct P { N: u32, x: u32 }".to_owned())), ("N".to_owned(), Ok("const N: u32 = 7".to_owned()))]);
    let mut read = |s: &str| {
        loop {
            match crate::blood::settle("f", s, &known) {
                Err(e) if e.is::<crate::blood::Needs>() => drop(known.insert(e.downcast::<crate::blood::Needs>().unwrap().0, Err("missing".into()))),
                other => return other,
            }
        }
    };
    let why = read("fn f(p: P) -> u32 { match p { P { N, x } => x, _ => 0 } }").err().unwrap();
    assert!(format!("{why:#}").contains("N alone in a pattern"), "{why:#}");
    let f = read("fn f(p: P) -> u32 ensures { r => r == 0 || p.N == 7 } { match p { P { N: N, x } => x, _ => 0 } }").unwrap();
    assert!(lower(&f).unwrap().claims.iter().all(|c| c.cert.as_ref().is_ok_and(|c| c.answer.is_ok())));
}

/// Which `a` a condition means, the parameter or the name in the pattern. The VMs of Blood 0.0.25 and 0.0.26 say the same.
#[test]
fn how_far_the_names_of_a_pattern_reach() {
    let known = crate::blood::Known::from([("T".to_owned(), Ok("enum T { App(u32, u32), Var(u32), Nil }".to_owned()))]);
    let is = "t is .App(a, _)";
    for (inner, s) in [
        (false, "!(IS && a > 3) || a > 100"),
        (false, "!(true && IS) || a > 100"),
        (false, "!(!(t is .Var(_)) && IS) || a > 100"),
        (false, "!(IS && true) || false || a > 100"),
        (false, "t is .Var(a) && a < 9 || a > 100"),
        (false, "(IS && a > 3) == (a > 100)"),
        (false, "if !(IS) || a > 3 { a > 100 } else { false }"),
        (false, "if !(IS && a > 9) { a > 100 } else { false }"),
        (true, "!(IS) || a > 100"),
        (true, "!((IS)) || a > 9 || a > 100"),
        (true, "(!(IS)) || a > 100"),
        (true, "a < 9 || !(IS) || a > 100"),
        (true, "(a < 9 || !(IS)) || a > 100"),
        (true, "a < 9 || (!(IS) || a > 9) || a > 100"),
        (true, "!(IS) || !(t is .App(_, a)) || a > 100"),
        (true, "(true && IS) && a > 100"),
        (true, "(IS && (a == 5 || a == 7)) && a > 100"),
    ] {
        let s = s.replace("IS", is);
        let f = format!("fn f(t:T, a:u32) -> bool requires t is .App(5, 0) && a == 200 ensures {{ r => r == {} }} {{ {s} }}", !inner);
        let f = crate::blood::settle("f", &f, &known).unwrap_or_else(|e| panic!("{s}: {e:#}"));
        assert!(proved(&lower(&f).unwrap()), "{s}");
    }
}

/// Words that never meet have an order of their own, and a whole proof can have as many steps as one path.
#[test]
fn independent_comparisons() {
    let known = crate::blood::Known::from([("Vec".into(), Err("missing".into()))]);
    let s = "fn f(v:Vec<u32>, w:Vec<u8>, n:u64, i:u64, most:u32)->u8 requires (i >= n || i < v.len()) && (i >= n || v[i] == 0 || v[i] > most || (v[i] - 1).to_u64() < w.len()) { if i >= n { return 0 }\n let d = v[i]\n if d == 0 || d > most { return 0 }\n w[(d - 1).to_u64()] }";
    let check = |s: &str| lower(&crate::blood::settle("f", s, &known).unwrap()).unwrap().claims[0].cert.as_ref().ok().map(|c| c.answer.is_ok());
    assert_eq!(check(s), Some(true));
    assert_ne!(check(&s.replace("d == 0 ||", "")), Some(true));
    assert_ne!(check(&s.replace("w[(d - 1)", "w[(d - 0)")), Some(true));
}

/// A proof can take a large product for any word. A counterexample can't.
#[test]
fn products_that_a_proof_need_not_know() {
    let known = crate::blood::Known::new();
    let check = |s: &str| {
        let f = crate::blood::settle("f", &format!("fn f{s}"), &known).unwrap_or_else(|e| panic!("{s}: {e:#}"));
        lower(&f).unwrap().claims.iter().map(|c| c.cert.as_ref().ok().map(|c| c.answer.is_ok())).collect::<Vec<_>>()
    };
    let good = vec![Some(true), Some(true)];
    const K: &str = "11400714819323198485";
    assert_eq!(check(&format!("(a:u64,m:u64)->u64 ensures {{ r => r <= m }} {{ let y = a.wrapping_mul({K})\n ((y ^ (y >> 31)) >> 5) & m }}")), good);
    assert_eq!(check("(a:u64,b:u64)->bool ensures { r => r } { a.wrapping_mul(b) == a.wrapping_mul(b) }"), good);
    assert_eq!(check("(a:u32,b:u32)->u32 ensures { r => r < 8 } { a.wrapping_mul(b) >> 29 }"), good);
    // The product matters here, so nothing may be refuted by a product that can't be.
    assert_eq!(check("(a:u32)->u32 ensures { r => r & 1 == a & 1 } { a.wrapping_mul(7) }"), good);
    assert_eq!(check("(a:u32)->u32 ensures { r => r & 1 == 0 } { a.wrapping_mul(7) }"), [Some(true), Some(false)]);
    assert_ne!(check(&format!("(a:u64)->bool ensures {{ r => r }} {{ a.wrapping_mul({K}) != 3 }}"))[1], Some(true));
    // A checked product still traps.
    assert_eq!(check("(a:u32)->u32 { a * 7 }"), [Some(false)]);
    assert_eq!(check("(a:u32)->u32 requires a < 9 { a * 7 }"), [Some(true)]);
}

#[test]
fn an_empty_promise_about_every_element_is_none() {
    let known = [
        ("none", "fn none(xs: [u32]) -> bool { for x in xs { if x >= 1 { return false } }\n true }"),
        ("some", "fn some(xs: [u32]) -> bool { for x in xs { if x == 0 { return false } }\n true }"),
        ("within", "fn within(xs: [u32], n: u64) -> bool { for x in xs { if x.to_u64() >= n { return false } }\n true }"),
        ("keep", "fn keep(mut v: [u32], a: u32) requires v.len() == 2 && within(v, 10) ensures { _ => within(v, 10) } { v[0] = a % 10 }"),
    ];
    let known = known.map(|(name, text)| (name.to_string(), Ok(text.to_string()))).into_iter().collect::<crate::blood::Known>();
    let model = |text: &str| lower(&crate::blood::settle("f", text, &known).unwrap());
    // No element is 1 or more, and the clause itself reads other elements than the first.
    for clause in [
        "none(v) && v.len() == 2 && v[0] != v[1]",
        "none(v) && k < v.len() && v[k] == 3",
        "none(v) && some(v) && k < v.len()",
        "none(v) && some(v) && v.len() > 7",
    ] {
        let found = model(&format!("fn f(v: [u32], k: u64) -> u32 requires {clause} {{ 7 }}"));
        assert!(found.is_err_and(|e| e.to_string().contains("admits no input")), "{clause}");
    }
    // The other elements of an example are zero, which `some` refuses. So Box has to find more of it.
    for clause in ["none(v) && v.len() == 2", "some(v)", "some(v) && v.len() == 3", "within(v, k) && v.len() == 2 && v[0] != v[1]"] {
        let found = model(&format!("fn f(v: [u32], k: u64) -> u32 requires {clause} {{ 7 }}")).unwrap();
        assert!(found.unsure.is_none(), "{clause}");
        assert_eq!(sure(&found), Some(true));
    }
    // The elements can all be the same, however many there are.
    assert!(model("fn f(v: [u32], k: u64) -> u32 requires some(v) && v.len() > 70 { 7 }").unwrap().unsure.is_none());
    // Too long to look at each element, none of them can be zero, and they can't all be the same.
    let long = model("fn f(v: [u32], k: u64) -> u32 requires some(v) && v.len() > 70 && v[0] != v[1] { 7 }").unwrap();
    assert!(long.unsure.is_some() && sure(&long).is_none());
    // The clause of a called function is assumed for some elements only, so an example that breaks it refutes nothing.
    for clause in ["r < 5", "r != 11", "r == v[0]"] {
        let found =
            model(&format!("fn f(mut v: [u32], a: u32) -> u32 requires v.len() == 2 && within(v, 10) ensures {{ r => {clause} }} {{ keep(mut v, a)\n v[1] }}"))
                .unwrap();
        assert!(!found.claims.iter().any(|c| c.cert.as_ref().is_ok_and(|c| c.answer.is_err())), "{clause}");
    }
}

#[test]
fn a_condition_on_every_element_is_only_assumed() {
    let list = Expr { ty: Ty::Seq(Rc::new(Ty::Word(32))), kind: Kind::Var(0) };
    let every = || {
        let small = Expr::var(9, Ty::Word(32)).binary("<", Expr { ty: Ty::Word(32), kind: Kind::Lit(10) }).unwrap();
        Expr { ty: Ty::Word(1), kind: Kind::Every(9, Box::new(list.clone()), Box::new(small)) }
    };
    let not = |e: Expr| Expr { ty: Ty::Word(1), kind: Kind::Unary("!".into(), Box::new(e)) };
    let (yes, no) = (|| Expr::truth(true), || Expr::truth(false));
    let flag = || Expr::var(1, Ty::Word(1));
    // Assumed: what follows may use it, and nothing is said where it fails.
    for e in [Expr::choose(every(), flag(), yes()).unwrap(), Expr::choose(not(every()), yes(), flag()).unwrap()] {
        e.assumes(true).unwrap();
        Expr::assert(e, flag()).assumes(false).unwrap();
    }
    let shown = [
        every(),
        not(every()),
        every().binary("&&", flag()).unwrap(),
        Expr { ty: Ty::Word(1), kind: Kind::Unary("duty".into(), Box::new(every())) },
        Expr::bind(5, every(), Expr::var(5, Ty::Word(1))),
        Expr::choose(flag(), every(), yes()).unwrap(),
        // These say something where it fails, or the wrong way round.
        Expr::choose(every(), yes(), flag()).unwrap(),
        Expr::choose(every(), flag(), no()).unwrap(),
        Expr::choose(not(every()), flag(), yes()).unwrap(),
        Expr::choose(not(every()).binary("&&", flag()).unwrap(), yes(), flag()).unwrap(),
    ];
    for e in shown {
        assert!(e.assumes(true).is_err(), "{e:?}");
        assert!(Expr::assert(e.clone(), flag()).assumes(false).is_err(), "{e:?}");
        // The same in a whole function: as its clause, and as a step of its body.
        let known = crate::blood::Known::new();
        let plain = || crate::blood::settle("f", "fn f(v: [u32], b: bool) -> bool ensures { r => r == b } { b }", &known).unwrap();
        lower(&plain()).unwrap();
        let mut f = plain();
        f.post = Some(e.clone());
        assert!(lower(&f).is_err());
        let mut f = plain();
        f.body = Expr::assert(e, f.body);
        assert!(lower(&f).is_err());
    }
}

#[test]
fn a_clause_about_part_of_a_value() {
    let known = [("none", "fn none(xs: [u32]) -> bool { for x in xs { if x >= 1 { return false } }\n true }")];
    let known = known.map(|(name, text)| (name.to_string(), Ok(text.to_string()))).into_iter().collect::<crate::blood::Known>();
    let model = |text: &str| lower(&crate::blood::settle("f", text, &known).unwrap());
    let found =
        model("fn f(a: [u32], b: [u32], c: bool) -> u32 requires none(if c { a } else { b }) && a.len() == 1 && b.len() == 1 && a[0] == 4 && b[0] == 4 { 7 }");
    assert!(found.is_err_and(|e| e.to_string().contains("every element of something other")));
    let found = model("fn f(xs: [[u32]], k: u64) -> u32 requires k < xs.len() && none(xs[k]) && 2 < xs[k].len() { 7 }");
    assert!(found.is_err_and(|e| e.to_string().contains("every element of something other")));
}

#[test]
fn a_clause_that_reads_an_element_itself() {
    let known = [
        ("low", "fn low(xs: [u64]) -> bool { for x in xs { if x >= 3 { return false } }\n true }"),
        ("zero", "fn zero(ys: [u8], i: u64) -> bool { ys[i] == 0 }"),
        ("few", "fn few(x: u64) -> bool { x < 2 }"),
    ];
    let known = known.map(|(name, text)| (name.to_string(), Ok(text.to_string()))).into_iter().collect::<crate::blood::Known>();
    let found = |clause: &str| {
        let text = format!("fn f(xs: [u64], ys: [u8]) -> u8 requires xs.len() > 0 && ys.len() > 2 && {clause} {{ ys[xs[0]] }}");
        lower(&crate::blood::settle("f", &text, &known).unwrap()).map(|m| sure(&m))
    };
    assert_eq!(found("low(xs) && few(xs[0])").unwrap(), Some(true));
    // `&&` goes from left to right, so here the elements are small by the time that one is an index.
    assert_eq!(found("low(xs) && zero(ys, xs[0])").unwrap(), Some(true));
    // The clause traps before it says that the elements are small, so it may not assume that.
    assert_ne!(found("zero(ys, xs[0]) && low(xs)").ok().flatten(), Some(true));
}

#[test]
fn a_call_whose_clause_reads_an_element_itself() {
    let known = |clause: &str| {
        [
            ("low", "fn low(xs: [u64]) -> bool { for x in xs { if x >= 3 { return false } }\n true }".to_owned()),
            ("there", "fn there(ys: [u8], i: u64) -> bool { ys[i] <= 255 }".to_owned()),
            ("g", format!("fn g(xs: [u64], ys: [u8]) -> u8 requires xs.len() > 0 && ys.len() > 2 && {clause} {{ 7 }}")),
        ]
        .map(|(name, text)| (name.to_owned(), Ok(text)))
        .into_iter()
        .collect::<crate::blood::Known>()
    };
    let found = |clause: &str, knows: &str| {
        let text = format!("fn f(xs: [u64], ys: [u8]) -> u8 requires xs.len() > 0 && ys.len() > 2{knows} {{ g(xs, ys) }}");
        crate::blood::settle("f", &text, &known(clause)).and_then(|f| lower(&f)).map(|m| sure(&m))
    };
    for clause in ["there(ys, xs[0]) && low(xs)", "low(xs) && there(ys, xs[0])"] {
        // The clause of the called function is no help for its own evaluation, nor for the caller who has to show it.
        for knows in ["", " && xs[0] != 9"] {
            assert_ne!(found(clause, knows).ok().flatten(), Some(true), "{clause}, {knows}");
        }
    }
    let knows = " && low(xs)";
    assert_eq!(found("low(xs) && there(ys, xs[0])", knows).unwrap(), Some(true));
    // This caller would be safe. But Box also checks `g` for any arguments, and there this clause can trap.
    assert_ne!(found("there(ys, xs[0]) && low(xs)", knows).ok().flatten(), Some(true));
}

/// Found by Rox: under a negation, or in a value that is used, a side that asks for nothing says something.
#[test]
fn a_condition_on_every_element_decides_no_value() {
    let list = Expr { ty: Ty::Seq(Rc::new(Ty::Word(32))), kind: Kind::Var(0) };
    let every = || {
        let small = Expr::var(9, Ty::Word(32)).binary("<", Expr { ty: Ty::Word(32), kind: Kind::Lit(10) }).unwrap();
        Expr { ty: Ty::Word(1), kind: Kind::Every(9, Box::new(list.clone()), Box::new(small)) }
    };
    let not = |e: Expr| Expr { ty: Ty::Word(1), kind: Kind::Unary("!".into(), Box::new(e)) };
    let (yes, no) = (|| Expr::truth(true), || Expr::truth(false));
    let through_not = || not(Expr::choose(every(), no(), yes()).unwrap());
    let known = crate::blood::Known::new();
    let source = "fn f(v: [u32], b: bool) -> bool requires v.len() == 2 && v[0] < 10 ensures { r => r } { true }";
    let plain = || crate::blood::settle("f", source, &known).unwrap();
    lower(&plain()).unwrap();
    let mut direct = plain();
    direct.post = Some(every());
    assert!(lower(&direct).is_err());
    let mut post = plain();
    post.post = Some(through_not());
    let mut assertion = plain();
    assertion.body = Expr::assert(through_not(), assertion.body);
    let mut result = plain();
    result.body = Expr::choose(every(), yes(), no()).unwrap();
    let mut looped = plain();
    looped.body = result.body.clone();
    looped.loops.push("any".into());
    // Control where the obligation says nothing when the assumption fails.
    let mut implication = plain();
    implication.post = Some(Expr::choose(every(), Expr::var(1, Ty::Word(1)), yes()).unwrap());
    lower(&implication).unwrap();
    let mut accepted = vec![];
    for (name, f) in [("post", post), ("assertion", assertion), ("result", result), ("looped", looped)] {
        if lower(&f).is_ok() {
            accepted.push(name);
        }
    }
    assert!(accepted.is_empty(), "every should be refused in {accepted:?}");
}
