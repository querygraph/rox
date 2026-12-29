//! Emit ordinary word equations and independently wire up a Boolean
//! proof search. AnTT must accept each resulting term at the type generated
//! from the equations, whether or not the two encodings agree.
use crate::{
    blood::{Expr, Function, Kind},
    circuit::{Certificate, Circuit, Id, OFF, ON},
    word::{self, Library},
};
use anyhow::{Result, bail, ensure};
use std::fmt::Write;

#[derive(Clone)]
struct Value {
    text: String,
    bits: Vec<Id>,
}

impl Value {
    fn bit(text: String, id: Id) -> Self {
        Self { text, bits: vec![id] }
    }
    fn lit(w: u8, v: u64) -> Self {
        let bits = (0..w).map(|i| ((v >> i) & 1) as Id).collect();
        Self { text: format!("({})", qualify(&word::literal(w, v))), bits }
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
        Self { text: format!("(let {name} : W.{} = {v} in {})", word::ty(width), self.text), bits: self.bits }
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
    Value { text: format!("(W.choose{} {} {} {})", x.width(), t.text, x.text, y.text), bits }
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
    let h = x.len() / 2;
    let l = eq(c, &x[..h], &y[..h]);
    let r = eq(c, &x[h..], &y[h..]);
    c.and(l, r)
}

fn cmp(c: &mut Circuit, a: &Value, b: &Value, tie: bool) -> Value {
    let mut rest = if tie { ON } else { OFF };
    for (&x, &y) in a.bits.iter().zip(&b.bits) {
        let l = c.sel(y, rest, ON);
        let h = c.sel(y, OFF, rest);
        rest = c.sel(x, l, h);
    }
    Value::bit(format!("(W.cmp{} {} {} W.{})", a.width(), a.text, b.text, if tie { "on" } else { "off" }), rest)
}

fn arithmetic(c: &mut Circuit, op: &str, a: &Value, b: &Value) -> Eval {
    let sub = op == "-" || op == "wrapping_sub";
    let name = if sub { "sub" } else { "add" };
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
    } else {
        Value::bit(format!("(W.{name}Ok{w} {} {})", a.text, b.text), if sub { carry } else { c.inv(carry) })
    };
    Eval { value: Value { text, bits }, safe }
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
    Value { text: format!("(W.{name} {})", x.text), bits }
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
    let amount = Value { text: "amount".into(), bits: count.bits.clone() };
    let mut stage = Value { text: "stage0".into(), bits: x.bits.clone() };
    for i in 0..w.ilog2() {
        let selector = Value::bit(word::path("amount".into(), count.width(), i as u8, 1), count.bits[i as usize]);
        let moved = fixed_shift(lib, &stage, 1 << i, left);
        let next = choose(c, &selector, &moved, &stage);
        let name = format!("stage{}", i + 1);
        write!(text, "let {name} = {} in ", next.text).unwrap();
        stage = Value { text: name, bits: next.bits };
    }
    // Keep high count bits in the bound. The value on a trapping path
    // is zero in the model and cannot discharge the safety question.
    let valid = cmp(c, &amount, &bound, false);
    let mut value = choose(c, &valid, &stage, &Value::lit(w, 0));
    value.text = format!("{text}{})", value.text);
    Eval { value, safe }
}

/// Add the shifted copies of `a` that the bits of `b` select. The exact product
/// fits if no copy loses a bit and no sum carries, since nothing is negative.
/// For a literal `n` that is the same as `a <= MAX / n`, which has a short proof.
fn multiply(c: &mut Circuit, lib: &mut Library, a: &Value, b: &Value, literal: Option<u64>, wrapping: bool) -> Eval {
    let w = a.width();
    let t = word::ty(w);
    let mut text = format!("(let factor : W.{t} = {} in let times : W.{t} = {} in ", a.text, b.text);
    let factor = Value { text: "factor".into(), bits: a.bits.clone() };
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
        let part = Value { text: format!("part{i}"), bits: part.bits };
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
        sum = Value { text: format!("sum{i}"), bits: next.value.bits };
    }
    if let Some(n) = bound {
        return Eval {
            value: Value { text: format!("{text}{})", sum.text), bits: sum.bits },
            safe: cmp(c, a, &Value::lit(w, (u64::MAX >> (64 - w)) / n), true),
        };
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
            let text = format!("(W.{func}{w} {} {})", a.text, b.text);
            let bits = a.bits.iter().zip(&b.bits).map(|(&x, &y)| f(c, x, y)).collect();
            Value { text, bits }
        }
        "+" | "-" | "wrapping_add" | "wrapping_sub" => return Ok(arithmetic(c, op, a, b)),
        _ => bail!("unsupported operator {op}"),
    };
    Ok(Eval::pure(value))
}

fn eval(c: &mut Circuit, lib: &mut Library, e: &Expr, env: &mut Vec<Value>) -> Result<Eval> {
    Ok(match &e.kind {
        Kind::Lit(x) => Eval::pure(Value::lit(e.width, *x)),
        Kind::Var(i) => Eval::pure(env[*i].clone()),
        Kind::Unary(op, x) => {
            let Eval { value: a, safe } = eval(c, lib, x, env)?;
            let value = if op == "cast" {
                let name = lib.projection(a.width(), 0, e.width);
                let mut bits = a.bits;
                bits.resize(e.width as usize, OFF);
                Value { text: format!("(W.{name} {})", a.text), bits }
            } else {
                let text = format!("(W.inv{} {})", e.width, a.text);
                let bits = a.bits.into_iter().map(|id| c.inv(id)).collect();
                Value { text, bits }
            };
            Eval { value, safe }
        }
        Kind::Binary(op, x, y) => {
            let a = eval(c, lib, x, env)?;
            let b = eval(c, lib, y, env)?;
            let Eval { value, safe } = match op.as_str() {
                "<<" | ">>" => shift(c, lib, &a.value, &b.value, op == "<<", &y.kind),
                "*" | "wrapping_mul" => {
                    // Multiplication commutes, and a literal needs far fewer sums.
                    let wrapping = op != "*";
                    match (literal(x), literal(y)) {
                        (Some(n), None) => multiply(c, lib, &b.value, &a.value, Some(n), wrapping),
                        (_, n) => multiply(c, lib, &a.value, &b.value, n, wrapping),
                    }
                }
                _ => operation(c, op, &a.value, &b.value)?,
            };
            let rhs = match op.as_str() {
                "&&" => implies(c, &a.value, b.safe),
                "||" if b.safe.text != "W.on" => choose(c, &a.value, &Value::yes(), &b.safe),
                _ => b.safe,
            };
            let both = conj(c, a.safe, rhs);
            Eval { value, safe: conj(c, both, safe) }
        }
        Kind::If(t, x, y) => {
            let test = eval(c, lib, t, env)?;
            let a = eval(c, lib, x, env)?;
            let b = eval(c, lib, y, env)?;
            let value = choose(c, &test.value, &a.value, &b.value);
            let safe = if a.safe.text == "W.on" && b.safe.text == "W.on" { Value::yes() } else { choose(c, &test.value, &a.safe, &b.safe) };
            Eval { value, safe: conj(c, test.safe, safe) }
        }
        Kind::Let(init, body) => {
            let a = eval(c, lib, init, env)?;
            let name = format!("v{}", env.len());
            env.push(Value { text: name.clone(), bits: a.value.bits });
            let b = eval(c, lib, body, env)?;
            env.pop();
            let value = b.value.bind(&name, init.width, &a.value.text);
            let safe = if b.safe.text == "W.on" { b.safe } else { b.safe.bind(&name, init.width, &a.value.text) };
            Eval { value, safe: conj(c, a.safe, safe) }
        }
        Kind::Assert(condition, body) => {
            let a = eval(c, lib, condition, env)?;
            let b = eval(c, lib, body, env)?;
            let holds = conj(c, a.safe, a.value);
            Eval { value: b.value, safe: conj(c, holds, b.safe) }
        }
    })
}
pub struct Model {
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
}

pub struct Claim {
    pub id: String,
    pub text: String,
    pub cert: Result<Certificate>,
    /// Both results, for an equality that fails at the certificate's input.
    pub results: Option<(u64, u64)>,
}

fn args(f: &Function, named: bool) -> String {
    (0..f.args.len()).map(|i| if named { format!(" (x{i} : W.{})", word::ty(f.args[i].1)) } else { format!(" x{i}") }).collect()
}

pub fn lower(f: &Function) -> Result<Model> {
    let mut c = Circuit::default();
    let mut lib = Library::default();
    let mut env: Vec<_> = f.args.iter().enumerate().map(|(i, &(_, w))| Value { text: format!("x{i}"), bits: c.input(i as u8, w) }).collect();
    let n = env.len();
    let pre = if let Some(p) = &f.pre { eval(&mut c, &mut lib, p, &mut env)? } else { Eval::pure(Value::yes()) };
    // Don't offer an apparently green guarantee to a caller who cannot exist.
    if f.pre.is_some() {
        let live = c.and(pre.safe.wire(), pre.value.wire());
        let none = c.inv(live);
        ensure!(c.certify(none, n)?.answer.is_err(), "the precondition admits no input");
    }
    let result = eval(&mut c, &mut lib, &f.body, &mut env)?;
    let name = &f.name;
    let params = args(f, false);
    let quant = if n == 0 { String::new() } else { format!("{} → ", args(f, true).trim()) };
    let mut code = String::from("use boxproof.Word as W\n");
    let mut output = |key: &str, w: u8, expr: &str| {
        writeln!(code, "\nabbrev pub {key}_{name} : {quant}W.{}\n{key}_{name}{params} = {expr}", word::ty(w)).unwrap();
    };
    output("value", f.ret, &result.value.text);
    if f.pre.is_some() {
        output("admitted", 1, &pre.value.text);
    }
    env.push(Value { text: format!("(value_{name}{params})"), bits: result.value.bits });
    let post = if let Some(p) = &f.post { eval(&mut c, &mut lib, p, &mut env)? } else { Eval::pure(Value::yes()) };
    let safe = conj(&mut c, result.safe, post.safe);
    let guarded = implies(&mut c, &pre.value, safe);
    let total = conj(&mut c, pre.safe, guarded);
    let mut claims = vec![];
    let mut goals = String::from("use boxproof.Word as W\nuse boxproof.Code\n");
    let mut claim = |key: &str, text: String, v: &Value, cert: Result<Certificate>| {
        let id = format!("{key}_{name}");
        output(key, 1, &v.text);
        writeln!(goals, "\nabbrev pub Goal_{id} : Type 0\nGoal_{id} = {quant}W.Same (Code.{id}{params}) W.on").unwrap();
        if let Ok(Certificate { answer: Err(values), .. }) = &cert {
            let witnesses = f.args.iter().zip(values).map(|((_, w), v)| format!(" ({})", qualify(&word::literal(*w, *v)))).collect::<String>();
            writeln!(goals, "\nabbrev pub Goal_counter_{id} : Type 0\nGoal_counter_{id} = W.Same (Code.{id}{witnesses}) W.off").unwrap();
        }
        claims.push(Claim { id, text, cert, results: None });
    };
    claim(
        "safe",
        format!(
            "entry is defined and admitted inputs cause no arithmetic or shift trap, including in the exit predicate{}",
            if f.obliged { ", and meet the contract of each called function" } else { "" }
        ),
        &total,
        c.certify(total.wire(), n),
    );
    if f.post.is_some() {
        let holds = implies(&mut c, &pre.value, post.value);
        let ok = conj(&mut c, Value::bit(format!("(safe_{name}{params})"), total.wire()), holds);
        let cert = if let Kind::If(test, left, right) = &f.body.kind {
            env.truncate(n);
            let condition = eval(&mut c, &mut lib, test, &mut env)?.value;
            let a = eval(&mut c, &mut lib, left, &mut env)?.value;
            let b = eval(&mut c, &mut lib, right, &mut env)?.value;
            env.push(Value::yes());
            let mut on_path = |branch: &Value, yes: bool| -> Result<Certificate> {
                env[n] = branch.clone();
                let asserted = eval(&mut c, &mut lib, f.post.as_ref().unwrap(), &mut env)?.value;
                let holds = implies(&mut c, &pre.value, asserted);
                let formula = c.and(total.wire(), holds.wire());
                let goal = if yes { c.sel(condition.wire(), ON, formula) } else { c.sel(condition.wire(), formula, ON) };
                c.certify(goal, n)
            };
            let when_true = on_path(&a, true);
            let when_false = on_path(&b, false);
            match (when_true, when_false) {
                (Ok(p), Ok(q)) => {
                    let answer = match (p.answer, q.answer) {
                        (Ok(t), Ok(e)) => {
                            let selected = format!("(W.choose{} choice {} {})", f.ret, a.text, b.text);
                            let pred = ok
                                .text
                                .replace(&format!("(value_{name}{params})"), &selected)
                                .replace(&format!("(safe_{name}{params})"), &format!("(Code.safe_{name}{params})"));
                            let body = format!("  Word.byTest {} (λ choice. {pred})\n    (\n{t})\n    (\n{e})", condition.text);
                            Ok(body.replace("W.", "Word."))
                        }
                        (Err(v), _) | (_, Err(v)) => Err(v),
                    };
                    Ok(Certificate { nodes: p.nodes + q.nodes, steps: p.steps + q.steps, answer })
                }
                _ => c.certify(ok.wire(), n),
            }
        } else {
            c.certify(ok.wire(), n)
        };
        claim("post", format!("returns and satisfies {}", f.ensures), &ok, cert);
    }
    Ok(Model { library: lib.text(), code, goals, claims, params, quant, spec: None, proof: None, foreign: None, extra: "" })
}

impl Model {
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
                // An equality states both results, their difference and any precondition.
                let term = match (claim.results.is_some(), self.extra.is_empty()) {
                    (false, _) => "same",
                    (true, true) => "(same, same, same)",
                    (true, false) => "(same, same, same, same)",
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
