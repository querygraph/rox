//! Look for an input on which a Blood function and its companion differ.
//! Nothing here is trusted. The evaluator reads just the word fragment of
//! AnTT that Box and Lox write, and gives up on anything else. A candidate
//! counts only after both kernels accept the theorem in spec.rs about it.
use crate::{blood::Function, model::Model};
use anyhow::{Context, Result, bail, ensure};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

/// Bounds all candidates together. A hard specification stays open.
const FUEL: usize = 20_000_000;
const DEPTH: usize = 300;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Witness {
    pub inputs: Vec<u64>,
    pub blood: u64,
    pub specification: u64,
}

#[derive(Clone, Debug, PartialEq)]
enum Term {
    Name(Option<String>, String),
    Apply(Box<Term>, Vec<Term>),
    Pair(Box<Term>, Box<Term>),
    Half(Box<Term>, bool),
    Let(String, Box<Term>, Box<Term>),
}

#[derive(Clone, Debug, PartialEq)]
enum Pattern {
    Any,
    Bind(String),
    Bit(bool),
    Pair(Box<Pattern>, Box<Pattern>),
}

type Clause = (Vec<Pattern>, Term);

#[derive(Default)]
struct Module {
    // None marks a definition outside the supported fragment.
    definitions: HashMap<String, Option<Vec<Clause>>>,
    aliases: HashMap<String, String>,
    names: HashMap<String, String>,
}

#[derive(Clone, Debug)]
enum Value {
    Bit(bool),
    Pair(Rc<(Value, Value)>),
    Function(String, String, Vec<Value>),
}

fn tokens(text: &str) -> Vec<String> {
    let mut result: Vec<String> = vec![];
    let mut word = String::new();
    for c in text.chars() {
        if c.is_ascii_alphanumeric() || c == '_' || c == '\'' {
            word.push(c);
            continue;
        }
        if !word.is_empty() {
            result.push(std::mem::take(&mut word));
        }
        if !c.is_whitespace() {
            result.push(c.into());
        }
    }
    if !word.is_empty() {
        result.push(word);
    }
    result
}

fn word(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && !["let", "in"].contains(&s)
}

struct Parser<'a> {
    rest: &'a [String],
    depth: usize,
}

impl Parser<'_> {
    fn peek(&self) -> &str {
        self.rest.first().map_or("", String::as_str)
    }

    fn next(&mut self) -> Result<String> {
        let (first, rest) = self.rest.split_first().context("unexpected end of a definition")?;
        self.rest = rest;
        Ok(first.clone())
    }

    fn eat(&mut self, expected: &str) -> Result<()> {
        ensure!(self.next()? == expected, "expected {expected}");
        Ok(())
    }

    fn name(&mut self) -> Result<String> {
        let s = self.next()?;
        ensure!(word(&s), "unsupported syntax {s}");
        Ok(s)
    }

    fn term(&mut self) -> Result<Term> {
        self.depth += 1;
        ensure!(self.depth < DEPTH, "deeply nested term");
        let result = if self.peek() == "let" {
            self.next()?;
            let name = self.name()?;
            if self.peek() == ":" {
                while self.peek() != "=" {
                    self.next()?;
                }
            }
            self.eat("=")?;
            let value = self.term()?;
            self.eat("in")?;
            Term::Let(name, Box::new(value), Box::new(self.term()?))
        } else {
            let head = self.atom()?;
            let mut args = vec![];
            while self.peek() == "(" || word(self.peek()) {
                args.push(self.atom()?);
            }
            if args.is_empty() { head } else { Term::Apply(Box::new(head), args) }
        };
        self.depth -= 1;
        Ok(result)
    }

    fn atom(&mut self) -> Result<Term> {
        let mut value = if self.peek() == "(" {
            self.next()?;
            let value = self.tuple()?;
            self.eat(")")?;
            value
        } else {
            let name = self.name()?;
            if self.peek() == "." && self.rest.get(1).is_some_and(|s| word(s)) {
                self.next()?;
                Term::Name(Some(name), self.name()?)
            } else {
                Term::Name(None, name)
            }
        };
        while self.peek() == "." {
            self.next()?;
            value = match self.next()?.as_str() {
                "0" => Term::Half(Box::new(value), false),
                "1" => Term::Half(Box::new(value), true),
                s => bail!("unsupported projection {s}"),
            };
        }
        Ok(value)
    }

    fn tuple(&mut self) -> Result<Term> {
        let first = self.term()?;
        if self.peek() != "," {
            return Ok(first);
        }
        self.next()?;
        Ok(Term::Pair(Box::new(first), Box::new(self.tuple()?)))
    }

    fn pattern(&mut self) -> Result<Pattern> {
        if self.peek() == "(" {
            self.next()?;
            let first = self.pattern()?;
            let result = if self.peek() == "," {
                self.next()?;
                Pattern::Pair(Box::new(first), Box::new(self.pattern()?))
            } else {
                first
            };
            self.eat(")")?;
            return Ok(result);
        }
        let mut name = self.name()?;
        let qualified = self.peek() == ".";
        if qualified {
            self.next()?;
            name = self.name()?;
        }
        Ok(match name.as_str() {
            "off" => Pattern::Bit(false),
            "on" => Pattern::Bit(true),
            _ if qualified => bail!("unsupported constructor {name}"),
            "_" => Pattern::Any,
            _ => Pattern::Bind(name),
        })
    }
}

impl Module {
    fn read(text: &str) -> Self {
        let mut module = Self::default();
        let mut chunks: Vec<String> = vec![];
        for line in text.lines() {
            let line = line.split("--").next().unwrap_or_default();
            if line.trim().is_empty() {
                continue;
            }
            match chunks.last_mut() {
                Some(chunk) if line.starts_with(char::is_whitespace) => {
                    chunk.push(' ');
                    chunk.push_str(line);
                }
                _ => chunks.push(line.to_owned()),
            }
        }
        for chunk in chunks {
            module.declare(&tokens(&chunk));
        }
        module
    }

    fn declare(&mut self, all: &[String]) {
        let s: Vec<_> = all.iter().map(String::as_str).collect();
        match s.as_slice() {
            ["use", "boxproof", ".", module] => {
                self.aliases.insert((*module).into(), (*module).into());
            }
            ["use", "boxproof", ".", module, "as", alias] => {
                self.aliases.insert((*alias).into(), (*module).into());
            }
            ["from", "boxproof", ".", module, "use", names @ ..] => {
                for name in names.iter().filter(|s| word(s)) {
                    self.names.insert((*name).into(), (*module).into());
                }
            }
            // An import from elsewhere binds nothing, so its use is refused.
            ["use" | "from", ..] => {}
            _ => {
                let start = s.iter().position(|s| !["abbrev", "pub"].contains(s)).unwrap_or(s.len());
                let rest = &all[start..];
                if let [name, next, ..] = rest
                    && word(name)
                    && name != "data"
                    && next != ":"
                {
                    let mut parser = Parser { rest: &rest[1..], depth: 0 };
                    let clause = parser.clause();
                    let known = self.definitions.entry(name.clone()).or_insert_with(|| Some(vec![]));
                    match (known.as_mut(), clause) {
                        (Some(clauses), Ok(clause)) if clauses.first().is_none_or(|c| c.0.len() == clause.0.len()) => clauses.push(clause),
                        _ => *known = None,
                    }
                }
            }
        }
    }
}

impl Parser<'_> {
    fn clause(&mut self) -> Result<Clause> {
        let mut patterns = vec![];
        while self.peek() != "=" {
            patterns.push(self.pattern()?);
        }
        self.eat("=")?;
        let body = self.term()?;
        ensure!(self.rest.is_empty(), "unsupported syntax {}", self.peek());
        Ok((patterns, body))
    }
}

struct Evaluator {
    modules: HashMap<&'static str, Module>,
    constants: RefCell<HashMap<(String, String), Value>>,
    fuel: RefCell<usize>,
}

fn matches(pattern: &Pattern, value: &Value, env: &mut Vec<(String, Value)>) -> Result<bool> {
    Ok(match (pattern, value) {
        (Pattern::Any, _) => true,
        (Pattern::Bind(name), v) => {
            env.push((name.clone(), v.clone()));
            true
        }
        (Pattern::Bit(a), Value::Bit(b)) => a == b,
        (Pattern::Pair(a, b), Value::Pair(v)) => matches(a, &v.0, env)? && matches(b, &v.1, env)?,
        _ => bail!("ill-typed pattern"),
    })
}

impl Evaluator {
    fn resolve(&self, module: &str, qualifier: Option<&str>, name: &str) -> Result<(String, String)> {
        let here = self.modules.get(module).context("missing module")?;
        let target = match qualifier {
            Some(q) => here.aliases.get(q).with_context(|| format!("unknown module {q}"))?.as_str(),
            None if here.definitions.contains_key(name) => module,
            None => here.names.get(name).map_or(module, String::as_str),
        };
        Ok((target.to_owned(), name.to_owned()))
    }

    fn eval(&self, module: &str, term: &Term, env: &mut Vec<(String, Value)>, depth: usize) -> Result<Value> {
        {
            let mut fuel = self.fuel.borrow_mut();
            *fuel = fuel.checked_sub(1).context("evaluation limit")?;
        }
        ensure!(depth < DEPTH, "evaluation is too deep");
        let depth = depth + 1;
        match term {
            Term::Name(qualifier, name) => {
                if qualifier.is_none()
                    && let Some((_, value)) = env.iter().rev().find(|(n, _)| n == name)
                {
                    return Ok(value.clone());
                }
                let (target, name) = self.resolve(module, qualifier.as_deref(), name)?;
                self.call(target, name, vec![], depth)
            }
            Term::Apply(head, args) => {
                let mut function = self.eval(module, head, env, depth)?;
                for arg in args {
                    let arg = self.eval(module, arg, env, depth)?;
                    let Value::Function(target, name, mut given) = function else { bail!("application of a word") };
                    given.push(arg);
                    function = self.call(target, name, given, depth)?;
                }
                Ok(function)
            }
            Term::Pair(a, b) => Ok(Value::Pair(Rc::new((self.eval(module, a, env, depth)?, self.eval(module, b, env, depth)?)))),
            Term::Half(value, high) => match self.eval(module, value, env, depth)? {
                Value::Pair(v) => Ok(if *high { v.1.clone() } else { v.0.clone() }),
                _ => bail!("projection from a bit"),
            },
            Term::Let(name, value, body) => {
                let value = self.eval(module, value, env, depth)?;
                env.push((name.clone(), value));
                let result = self.eval(module, body, env, depth);
                env.pop();
                result
            }
        }
    }

    fn call(&self, module: String, name: String, args: Vec<Value>, depth: usize) -> Result<Value> {
        let known = self.modules.get(module.as_str()).with_context(|| format!("unknown module {module}"))?;
        let Some(definition) = known.definitions.get(&name) else {
            return match name.as_str() {
                "off" => Ok(Value::Bit(false)),
                "on" => Ok(Value::Bit(true)),
                _ => bail!("unknown definition {name}"),
            };
        };
        let clauses = definition.as_ref().with_context(|| format!("unsupported definition {name}"))?;
        let arity = clauses.first().context("empty definition")?.0.len();
        if args.len() < arity {
            return Ok(Value::Function(module, name, args));
        }
        let key = (module, name);
        if arity == 0
            && let Some(value) = self.constants.borrow().get(&key)
        {
            return Ok(value.clone());
        }
        for (patterns, body) in clauses {
            let mut env = vec![];
            let mut fits = true;
            for (pattern, value) in patterns.iter().zip(&args) {
                fits = fits && matches(pattern, value, &mut env)?;
            }
            if fits {
                let value = self.eval(&key.0, body, &mut env, depth)?;
                if arity == 0 {
                    self.constants.borrow_mut().insert(key, value.clone());
                }
                return Ok(value);
            }
        }
        bail!("no clause applies")
    }
}

fn encode(width: u8, value: u64) -> Value {
    if width == 1 {
        return Value::Bit(value & 1 == 1);
    }
    let half = width / 2;
    Value::Pair(Rc::new((encode(half, value), encode(half, value >> half))))
}

fn decode(width: u8, value: &Value) -> Result<u64> {
    Ok(match value {
        Value::Bit(b) if width == 1 => u64::from(*b),
        Value::Pair(v) if width > 1 => decode(width / 2, &v.0)? | (decode(width / 2, &v.1)? << (width / 2)),
        _ => bail!("a result of another width"),
    })
}

/// Simple inputs first, so that the reported difference is easy to read.
/// The order and the later mixed values are fixed to keep reports identical.
fn candidates(widths: &[u8]) -> Vec<Vec<u64>> {
    let zero = vec![0; widths.len()];
    let one = |index: usize, value: u64| {
        let mut v = zero.clone();
        v[index] = value;
        v
    };
    let mut all = vec![zero.clone()];
    all.extend((0..widths.len()).map(|i| one(i, 1)));
    all.push(vec![1; widths.len()]);
    all.extend((0..widths.len()).map(|i| one(i, u64::MAX)));
    all.push(vec![u64::MAX; widths.len()]);
    for (i, w) in widths.iter().enumerate() {
        all.extend((1..*w).map(|bit| one(i, 1 << bit)));
    }
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for _ in 0..64 {
        all.push(widths.iter().map(|_| next()).collect());
    }
    for v in &mut all {
        for (value, w) in v.iter_mut().zip(widths) {
            *value &= u64::MAX >> (64 - w);
        }
    }
    all
}

fn search(f: &Function, m: &Model, spec: &str) -> Result<Option<Witness>> {
    let mut modules = HashMap::from([("Word", Module::read(&m.library)), ("Code", Module::read(&m.code)), ("Spec", Module::read(spec))]);
    if let Some(foreign) = &m.foreign {
        let (word, code) = foreign.modules();
        modules.insert("CppWord", Module::read(word));
        modules.insert("Cpp", Module::read(&code));
    }
    let machine = Evaluator { modules, constants: RefCell::default(), fuel: RefCell::new(FUEL) };
    let widths = f.args.iter().map(|(_, w)| *w).collect::<Vec<_>>();
    let apply = |module: &str, name: String, inputs: &[u64], width: u8| -> Result<u64> {
        let mut value = machine.call(module.into(), name, vec![], 0)?;
        for (input, w) in inputs.iter().zip(&widths) {
            let Value::Function(target, name, mut given) = value else { bail!("unexpected number of parameters") };
            given.push(encode(*w, *input));
            value = machine.call(target, name, given, 0)?;
        }
        decode(width, &value)
    };
    for inputs in candidates(&widths) {
        if f.pre.is_some() && apply("Code", format!("admitted_{}", f.name), &inputs, 1)? != 1 {
            continue;
        }
        // The model has a value even where Blood traps. Only a result that is returned can differ.
        if apply("Code", format!("safe_{}", f.name), &inputs, 1)? != 1 {
            continue;
        }
        let blood = apply("Code", format!("value_{}", f.name), &inputs, f.ret)?;
        let specification = apply("Spec", f.name.clone(), &inputs, f.ret)?;
        if blood != specification {
            return Ok(Some(Witness { inputs, blood, specification }));
        }
    }
    Ok(None)
}

/// No answer here means nothing about the equality. It stays with the proof.
pub fn find(f: &Function, m: &Model, spec: &str) -> Option<Witness> {
    search(f, m, spec).ok().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{blood::parse, model::lower};

    const PAIR: &str = "fn pair(a:u32, b:u32)->u64 { (a.to_u64()<<32) | b.to_u64() }";

    fn against(code: &str, spec: &str) -> Result<Option<Witness>> {
        let f = parse("pair", code).unwrap();
        search(&f, &lower(&f).unwrap(), spec)
    }

    #[test]
    fn evaluation_agrees_with_native_words() {
        type Native = fn(u64, u64) -> u64;
        let cases: [(&str, Native); 6] = [
            ("a.wrapping_add(b)", |a, b| u64::from((a as u16).wrapping_add(b as u16))),
            ("a.wrapping_sub(b)", |a, b| u64::from((a as u16).wrapping_sub(b as u16))),
            ("(a & b) ^ (a | b)", |a, b| (a & b) ^ (a | b)),
            ("if a < b { a } else { b }", |a, b| a.min(b)),
            ("(a << 3) | (b >> 5)", |a, b| ((a << 3) & 0xffff) | (b >> 5)),
            ("let c = a ^ b (c & 255) ^ a", |a, b| ((a ^ b) & 255) ^ a),
        ];
        for (body, native) in cases {
            let f = parse("pair", &format!("fn pair(a:u16, b:u16)->u16 {{ {body} }}")).unwrap();
            let m = lower(&f).unwrap();
            let modules = HashMap::from([("Word", Module::read(&m.library)), ("Code", Module::read(&m.code))]);
            let machine = Evaluator { modules, constants: RefCell::default(), fuel: RefCell::new(FUEL) };
            for v in candidates(&[16, 16]) {
                let value = machine.call("Code".into(), "value_pair".into(), v.iter().map(|x| encode(16, *x)).collect(), 0).unwrap();
                assert_eq!(decode(16, &value).unwrap(), native(v[0], v[1]), "{body} {v:?}");
            }
        }
    }

    #[test]
    fn the_first_difference_is_a_simple_input() {
        let spec = "use boxproof.Word as W\nabbrev pub pair : W.W32 → W.W32 → W.W64\npair row sub = (sub, row) -- low half first\n";
        assert_eq!(against(PAIR, spec).unwrap(), None);
        let found = against(&PAIR.replace("<<32", "<<31"), spec).unwrap().unwrap();
        assert_eq!(found, Witness { inputs: vec![1, 0], blood: 1 << 31, specification: 1 << 32 });
    }

    #[test]
    fn a_precondition_limits_the_inputs() {
        let spec = "use boxproof.Word as W\npair x = W.zero8\n";
        let code = |pre: &str| format!("fn pair(x:u8)->u8 {pre} {{ x }}");
        assert_eq!(against(&code(""), spec).unwrap().unwrap().inputs, vec![1]);
        assert_eq!(against(&code("requires x > 1"), spec).unwrap().unwrap().inputs, vec![255]);
        assert_eq!(against(&code("requires x == 0"), spec).unwrap(), None);
    }

    #[test]
    fn clauses_and_two_bit_types() {
        let spec = "use boxproof.Word as B
swap : B.Bit → B.Bit
swap B.off = B.on
swap B.on = B.off
use boxproof.Word as C
abbrev pub pair : B.Bit → B.Bit
pair x = swap (swap
  x)
";
        let same = "fn pair(x:bool)->bool { x }";
        assert_eq!(against(same, spec).unwrap(), None);
        let found = against(same, &spec.replace("(swap\n  x)", "x")).unwrap().unwrap();
        assert_eq!((found.inputs, found.blood, found.specification), (vec![0], 0, 1));
    }

    #[test]
    fn unsupported_text_gives_no_witness() {
        for spec in [
            "pair = λ x y. x",
            "use other.Word as W\npair x y = W.zero64",
            "use boxproof.Word as W\npair x = W.zero64",
            "use boxproof.Word as W\npair x y = W.zero32",
            "pair x y = pair x y",
            "",
        ] {
            assert!(against(PAIR, spec).is_err(), "{spec}");
        }
    }
}
