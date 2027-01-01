//! Parse definitions returned by "blood show". A successful Blood check
//! comes first. A name that isn't local stands for a constant, a type or a
//! free function of the package, read from its own definition and put in its
//! place. Never guess the meaning of a type, method, attribute or effect.
mod product;
mod service;
mod wide;

use crate::expr::{At, BOOL, Enum, Expr, Field, IS, Kind, PREFIX, Struct, TAG, Ty, prec, run, signed};
use anyhow::{Context, Result, bail, ensure};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

/// One written clause. Unlike the model's conjunction, this preserves the
/// order across both kinds, including on functions with loops.
#[derive(Debug)]
pub struct ContractClause {
    pub kind: &'static str,
    pub index: usize,
    pub words: String,
}

#[derive(Debug)]
pub struct Function {
    lengths: BTreeSet<usize>,
    /// Pairs of bounds on the two moving ends of a search interval.
    intervals: BTreeSet<usize>,
    /// A variable divisor may benefit from a second reading.
    variable_divisor: bool,
    /// The called functions whose loops are in it.
    pub inner: BTreeSet<String>,
    pub name: String,
    pub signature: String,
    pub params: Vec<(String, Ty)>,
    /// The slot of the result in `ensures`. The parameters have the first ones.
    pub out: usize,
    /// The parameters, if each is one word. A companion specification needs that.
    pub args: Vec<(String, u8)>,
    /// The width of the result. Zero if it is more than one word.
    pub ret: u8,
    /// The name that C code calls the function by, as `@export` writes it. Blood's compiler checks no caller there.
    pub exported: Option<String>,
    /// The words of each `requires`, in the order of the text.
    pub requires: Vec<String>,
    pub contract: Vec<ContractClause>,
    /// The words of every `ensures`, in the order of the text.
    pub ensures: String,
    /// Each `ensures` with its words, where there are several and the function has no loop. Together they are `post`.
    pub clauses: Vec<(String, Expr)>,
    pub pre: Option<Expr>,
    pub post: Option<Expr>,
    pub body: Expr,
    /// The definitions that the signature and the two clauses refer to, directly or not. Part of what the contract means.
    pub meaning: Vec<String>,
    /// Which definition refers to which. Blood has to confirm each pair.
    pub edges: BTreeSet<(String, String)>,
    /// Service declarations needed by this model and operations whose replies it uses.
    pub services: BTreeSet<String>,
    pub replies: BTreeMap<String, service::Reply>,
    /// Whether a called function has a contract of its own.
    pub obliged: bool,
    /// It makes a sequence whose length no parameter bounds.
    pub filled: bool,
    /// The `mut` parameters.
    pub last: Vec<String>,
    /// The slots of the parameters.
    pub slots: Vec<usize>,
    /// What each loop is taken for. With one, the body gives the truth of the clause on every path,
    /// and the parameters include any state between two turns.
    pub loops: Vec<String>,
    /// Conditions on the parameters that could rule out a trap. Nothing says that they do, or that all are needed.
    pub wants: Vec<String>,
    /// Where the condition of a `requires` stands in the text. Without one, the place for it.
    pub place: (usize, usize),
}

impl Function {
    /// Whether a specification in AnTT can stand beside it, with a word for each parameter.
    pub fn plain(&self) -> bool {
        self.services.is_empty() && self.loops.is_empty() && self.ret > 0 && self.args.len() == self.params.len()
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

fn signed_width(token: &str) -> Option<u8> {
    token.starts_with('i').then(|| width(&token.replacen('i', "u", 1))).flatten()
}

fn numeral(token: &str) -> Result<Expr> {
    if let Some((s, suffix)) = token.split_once('i') {
        return numeral(s)?.resolve(&signed(signed_width(&format!("i{suffix}")).context("unsupported numeral")?));
    }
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

/// The length of the string that starts here, with the strings inside its `${..}`.
fn quoted(s: &str) -> Result<usize> {
    let bytes = s.as_bytes();
    let mut at = 1;
    loop {
        match bytes.get(at).context("unclosed string")? {
            b'"' => return Ok(at + 1),
            b'\\' => at += 2,
            b'\n' => bail!("unsupported string of several lines"),
            b'$' if bytes.get(at + 1) == Some(&b'$') => at += 2,
            b'$' if bytes.get(at + 1) == Some(&b'{') => at += 1 + braced(&s[at + 1..])?,
            _ => at += 1,
        }
    }
}

/// The length of the code in braces that starts here.
fn braced(s: &str) -> Result<usize> {
    let bytes = s.as_bytes();
    let (mut at, mut level) = (0, 0);
    loop {
        match bytes.get(at).context("unclosed code in a string")? {
            b'"' => at += quoted(&s[at..])? - 1,
            b'\'' => bail!("unsupported character in the code of a string"),
            b'{' => level += 1,
            b'}' => level -= 1,
            _ => {}
        }
        at += 1;
        if level == 0 {
            return Ok(at);
        }
    }
}

/// The tokens, and whether each is the first on its line.
pub(crate) fn tokens(mut source: &str) -> Result<(Vec<&str>, Vec<bool>)> {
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
            let marks = source[len..].bytes().take_while(|c| *c == b'#').count();
            if source.as_bytes().get(len + marks) != Some(&b'"') {
                len
            } else if let Some(rest) = source.strip_prefix("b\"") {
                let end = 2 + rest.find('"').context("unclosed byte string")?;
                let bytes = &source[2..end];
                ensure!(
                    (1..=64).contains(&bytes.len()) && bytes.bytes().all(|b| (32..=126).contains(&b) && !matches!(b, b'\\' | b'$')),
                    "unsupported byte string"
                );
                end + 1
            } else {
                ensure!(&source[..len] == "r", "unsupported kind of string");
                let open = len + marks + 1;
                let end = format!("\"{}", "#".repeat(marks));
                open + source[open..].find(&end).context("unclosed string")? + end.len()
            }
        } else if b == b'\'' {
            let inside = if source[1..].starts_with('\\') { 2 } else { 1 };
            ensure!(source.as_bytes().get(1 + inside) == Some(&b'\'') && source.is_char_boundary(1 + inside), "unsupported character");
            2 + inside
        } else if b == b'"' {
            ensure!(!source.starts_with("\"\"\""), "unsupported string of several lines");
            quoted(source)?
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
/// Marks a condition that is a mere guess: with a call in it, or about one turn of a loop.
pub const LOOSE: char = '\u{3}';
pub const TURN: char = '\u{4}';

/// A condition without its marks, and how much of a guess it is: 0 for none, 1 for one about a turn, 2 for one with a call.
pub fn unmarked(words: &str) -> (String, u8) {
    let guess = if words.contains(LOOSE) { 2 } else { u8::from(words.contains(TURN)) };
    (words.replace([LOOSE, TURN], ""), guess)
}
/// The most arms before the last one that a condition names.
const FEW: usize = 3;
/// These stand before a bracket without being a function.
const KEYWORDS: [&str; 12] = ["if", "match", "is", "in", "return", "fail", "let", "mut", "move", "else", "while", "for"];

/// What a step asks for, if these tests came out as they say.
#[derive(Clone, PartialEq)]
struct Want {
    tests: Vec<(String, bool)>,
    text: String,
}

impl Want {
    fn words(&self) -> String {
        let mut all = String::new();
        // What a test says in one turn, it may not say in another.
        for (test, yes) in self.tests.iter().filter(|(test, _)| !test.contains(TURN)) {
            let part = if *yes { denied(test) } else { wrap_or(test) };
            all.push_str(&format!("{} || ", nameless(part)));
        }
        let text = format!("{all}{}", self.text);
        if all.is_empty() { text } else { format!("({text})") }
    }
}

/// Blood refuses names in a pattern that isn't negated and has no `&&` after it, since nothing can use them.
fn nameless(test: String) -> String {
    let Some((value, pattern)) = test.split_once(" is ") else { return test };
    if test.starts_with('!') || test.contains("&&") || test.contains("||") {
        return test;
    }
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut out = format!("{value} is ");
    let mut rest = pattern;
    while let Some(at) = rest.find(word) {
        let end = rest[at..].find(|c| !word(c)).map_or(rest.len(), |n| at + n);
        let (before, name) = (&rest[..at], &rest[at..end]);
        let new = name.starts_with(|c: char| c.is_ascii_lowercase()) && !before.ends_with('.') && !matches!(name, "true" | "false");
        out.push_str(before);
        out.push_str(if new { "_" } else { name });
        rest = &rest[end..];
    }
    out + rest
}

/// The tests that stand under an `||`.
fn wrap_or(test: &str) -> String {
    if test.contains("&&") || test.contains("||") { wrap(test.to_owned()) } else { test.to_owned() }
}

/// The opposite of a test, as short as it goes.
fn denied(test: &str) -> String {
    const PAIRS: [(&str, &str); 6] = [(" < ", " >= "), (" >= ", " < "), (" > ", " <= "), (" <= ", " > "), (" == ", " != "), (" != ", " == ")];
    if let Some(rest) = test.strip_prefix('!').filter(|rest| whole(rest)) {
        return rest.to_owned();
    }
    // Blood takes no name out of a negated `&&`, so each side gets its own negation.
    if test.contains(" is ") && test.contains(" && ") && !test.contains("||") {
        let mut level = 0;
        let mut from = 0;
        let mut parts = vec![];
        for (i, c) in test.char_indices() {
            level += i32::from(c == '(') - i32::from(c == ')');
            if level == 0 && test[i..].starts_with(" && ") {
                parts.push(denied(&test[from..i]));
                from = i + 4;
            }
        }
        if from > 0 {
            parts.push(denied(&test[from..]));
            return parts.join(" || ");
        }
    }
    let mut found = PAIRS.iter().filter(|(op, _)| test.contains(op));
    if let (Some((op, other)), None) = (found.next(), found.next())
        && test.matches(op).count() == 1
        && !test.contains("&&")
        && !test.contains("||")
        && !test.starts_with('!')
    {
        return test.replace(op, other);
    }
    format!("!{}", wrap(test.to_owned()))
}

/// The code after an `if` is read once for each arm. What both ask for needs no test.
fn merged(mut wants: Vec<Want>) -> Vec<String> {
    let mut i = 0;
    while i < wants.len() {
        let mut j = i + 1;
        let mut again = false;
        while j < wants.len() {
            let (a, b) = (&wants[i], &wants[j]);
            if a.text != b.text {
                j += 1;
                continue;
            }
            let within = |a: &Want, b: &Want| a.tests.iter().all(|t| b.tests.contains(t));
            if within(a, b) {
                wants.remove(j);
                continue;
            }
            if within(b, a) {
                wants[i].tests = b.tests.clone();
                wants.remove(j);
                again = true;
                continue;
            }
            // The rest is the same, and one test has both answers.
            let other = |(test, yes): &(String, bool)| b.tests.contains(&(test.clone(), !yes));
            let split = a.tests.iter().position(other);
            if let Some(at) = split
                && a.tests.len() == b.tests.len()
                && a.tests.iter().enumerate().all(|(k, t)| k == at || b.tests.contains(t))
            {
                wants[i].tests.remove(at);
                wants.remove(j);
                again = true;
                continue;
            }
            j += 1;
        }
        // A shorter condition can now cover an earlier one.
        i = if again { 0 } else { i + 1 };
    }
    let mut seen = BTreeSet::new();
    wants.iter().map(Want::words).filter(|w| seen.insert(w.clone())).collect()
}

/// Words that keep their meaning beside any operator.
fn wrap(words: String) -> String {
    if whole(&unmarked(&words).0) { words } else { format!("({words})") }
}

/// The length of this sequence. That of a slice follows from its bounds.
fn length(words: &str) -> String {
    let mut level = 0;
    let open = words.char_indices().rev().find(|(_, c)| {
        level += i32::from(*c == ']') - i32::from(*c == '[');
        level == 0
    });
    if let Some((of, (from, to))) = open.and_then(|(at, _)| Some((&words[..at], words[at + 1..].strip_suffix(']')?.split_once("..")?))) {
        let (from, to) = (from.trim(), to.trim());
        let to = if to.is_empty() { length(of) } else { wrap(to.to_owned()) };
        return if matches!(from, "" | "0") { to } else { format!("({to} - {})", wrap(from.to_owned())) };
    }
    format!("{words}.len()")
}

/// Whether the words stand together: no operator is outside of one pair of parentheses.
fn whole(words: &str) -> bool {
    let mut level = 0;
    let closed = words.starts_with('(')
        && words.char_indices().all(|(i, c)| {
            level += i32::from(c == '(') - i32::from(c == ')');
            level > 0 || i + 1 == words.len()
        });
    closed || !words.contains(' ')
}

/// A saturating function of Blood's library for unsigned words, by its full name: whether it adds, and the width.
/// The library has `saturating_sub` for `u32` and `u64` only.
fn saturated(path: &str) -> Option<(bool, u8)> {
    let (of, method) = path.strip_prefix("std.u")?.split_once('.')?;
    let w = of.parse::<u8>().ok()?;
    match (method, w) {
        ("saturating_add", 8 | 16 | 32 | 64) => Some((true, w)),
        ("saturating_sub", 32 | 64) => Some((false, w)),
        _ => None,
    }
}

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
    services: BTreeSet<String>,
    replies: BTreeMap<String, service::Reply>,
    obliged: bool,
    filled: bool,
    depth: usize,
    slots: usize,
    /// Code after a branch is read once for each arm, so bound the total.
    steps: usize,
    /// Values that a loop leaves open. The theorem holds for all of them.
    fresh: Vec<(String, usize, Ty)>,
    /// Each loop by its place, with the guesses about it.
    loops: BTreeMap<(String, usize), (String, BTreeMap<usize, String>)>,
    /// Functions without a loop of their own that call one with a loop.
    around: BTreeSet<String>,
    /// Functions other than the first that lead back to themselves. Each is proved for all of its arguments.
    again: BTreeSet<String>,
    /// Take each call by the contract of the called function, whose code is checked for any arguments.
    apart: bool,
    /// Guess more about loops.
    more: bool,
    lengths: BTreeSet<usize>,
    intervals: BTreeSet<usize>,
    variable_divisor: bool,
    tight: bool,
    /// Read only what the next function promises.
    promise: bool,
    /// The next function stands in a `requires`, where one that looks at each element is a condition on all of them.
    every: bool,
    /// The guesses in use.
    active: BTreeSet<usize>,
    /// Ask only for this guess, to see whether it holds.
    only: Option<usize>,
    /// What each step that can trap asks for, in terms of the parameters.
    wants: Vec<Want>,
    /// Where the `requires` of the first function stands in its text, or could stand.
    place: (usize, usize),
}

#[derive(Clone)]
struct Frame {
    names: usize,
    /// Where the code goes on. Without it the block gives the value.
    resume: Option<usize>,
    /// The loop, if this is the block of one.
    turn: Option<Rc<Turn>>,
    /// Where the value of the block goes, if a statement takes it.
    sink: Option<Rc<Sink>>,
    /// Each `defer` that has run here: the place of its block, and how many names there were.
    defers: Vec<(usize, usize)>,
}

/// A `let` or an assignment whose value comes from an `if`, a `match` or a loop. Each arm goes on with the code after it.
struct Sink {
    /// The place of the value in the text, and of the code after it.
    at: usize,
    after: usize,
    /// How many names and blocks there are outside of the value.
    names: usize,
    frames: usize,
    ty: Option<Ty>,
    into: Into,
}

#[derive(Clone)]
enum Into {
    /// The place of the name.
    Name(usize),
    /// The place of the pattern, and of the end of it.
    Pattern(usize, usize),
    Place(Spot),
}

#[derive(Clone)]
struct Name<'a> {
    text: &'a str,
    /// The present value. An assignment takes a new slot.
    value: Expr,
    /// The same value in terms of the parameters, if a contract could say it.
    says: Option<String>,
    /// The place that this name stands for, in `for x in mut v`.
    alias: Option<Spot>,
}

struct Reader<'a, 's> {
    shared: &'s mut Shared<'a>,
    space: String,
    /// Operations available through the needs row of this function only.
    operations: BTreeMap<String, service::Operation>,
    ts: Vec<&'a str>,
    first: Vec<bool>,
    pos: usize,
    /// Whether arithmetic wraps here. In a clause it never does.
    wrap: bool,
    /// Whether the first half of a `>>` is read.
    half: bool,
    names: Vec<Name<'a>>,
    frames: Vec<Frame>,
    /// Names before this one can't be assigned here, since the change would be lost.
    fence: usize,
    /// A pattern has bound names in alternatives.
    either: bool,
    /// The names that hold if the expression before is false, and whether it is only `value is pattern`.
    denied: Vec<Name<'a>>,
    fitted: bool,
    /// The value that a pattern is about, in terms of the parameters.
    told: Option<String>,
    /// Whether the pattern is inside a variant. No path leads there, so a condition has to repeat the pattern.
    inside: bool,
    /// What the function gives, where a return can stand.
    ret: Option<Rc<Way>>,
    /// The effects of the present statement, which come before its value.
    steps: Vec<Step>,
    /// In a function with a loop each path ends in the truth of the clause, over the result in this slot.
    check: Option<Rc<(usize, Option<Expr>)>>,
    /// Which names each loop changes, with their types.
    /// For each loop the names that its turns change, with the parts of them that get written.
    changed: BTreeMap<usize, BTreeMap<usize, Written>>,
    /// The slots of the parameters, and what calls take into account that this function writes. Each return shows that the rest is as before.
    keeps: Option<(Vec<usize>, Parts)>,
    /// The parts of the `requires`, of which each holds.
    given: Vec<Expr>,
    /// Locals that start as another value, as in `let h = t`.
    starts: Vec<(usize, Expr)>,
    /// This is a `requires`.
    asks: bool,
    /// Every part of a name that was written so far. It can have too many, since a loop is read several times.
    wrote: Vec<(usize, Vec<usize>)>,
    /// The types that the arms of a sink have, by the place of the value.
    sunk: BTreeMap<usize, Ty>,
    /// The sinks where an arm has only a literal, so that its type has to come from another one.
    untyped: BTreeSet<usize>,
    /// The tests that lead here, in terms of the parameters.
    tests: Vec<(String, bool)>,
    /// The words of the receiver of the method that comes next.
    receiver: Option<String>,
    /// The words of the arguments that were read last.
    said: Vec<Option<String>>,
}

/// How a function ends.
#[derive(Clone)]
struct Way {
    ret: Ty,
    /// `Ok` with the result, or one of the errors.
    outcome: Option<Rc<Enum>>,
    /// The `mut` parameters. Their last values belong to what the function gives, also if it fails.
    muts: Vec<usize>,
    full: Ty,
}

enum Step {
    Let(usize, Expr),
    /// End the function with the second if the first holds.
    Leave(Expr, Expr),
    /// This has to hold.
    Assert(Expr),
}

/// The type of a name, and which parts of it get written.
type Written = (Ty, Vec<Vec<usize>>);

/// A local by its place in the names, and the way to a part of it.
type Spot = (usize, Vec<At>);

const OUTCOME: &str = "Result<";
/// How deep expressions, blocks and calls may nest together. A frame can take some kilobytes, so `lib.rs` gives the work a large stack.
const DEPTH: usize = 400;

const BIG: &str = "std.bigint.BigInt";
/// A `Box` of the library, whatever it holds. Box the tool says nothing about its value.
const BOXED: &str = "std.Box";
/// An atomic word, before its type.
const ATOMIC: &str = "std.sync.Atomic<";

/// A SIMD vector as `simd<u32, 8>`. Box knows its type, and nothing of what it holds.
const SIMD: &str = "simd<";

fn simd(of: &str, lanes: u64) -> Ty {
    Ty::Opaque(format!("{SIMD}{of}, {lanes}>"))
}

/// The type of a lane and the number of lanes, as in `u32x8`.
fn lanes(name: &str) -> Option<(&str, u64)> {
    let (of, n) = name.split_once('x')?;
    let n = n.parse::<u64>().ok().filter(|n| matches!(n, 2 | 4 | 8 | 16 | 32 | 64))?;
    (of != "bool" && width(of).or(signed_width(of)).is_some()).then_some((of, n))
}

fn option(ty: Ty) -> Ty {
    let value = Field { name: "value".into(), ty: ty.clone(), default: None };
    let variants = vec![("None".into(), vec![]), ("Some".into(), vec![value])];
    Ty::Enum(Rc::new(Enum { name: format!("Option<{ty}>"), variants, eq: true, hash: true }))
}

/// The answer of `a.cmp(b)`.
fn ordering() -> Ty {
    let variants = Vec::from(["Less", "Equal", "Greater"].map(|name| (name.to_owned(), vec![])));
    Ty::Enum(Rc::new(Enum { name: "Ordering".into(), variants, eq: false, hash: false }))
}

/// Whether something runs only code of the library on these values: comparing, hashing or cloning.
/// `own` says it for a type of the package.
fn plain(ty: &Ty, own: &dyn Fn(bool, bool) -> bool) -> bool {
    match ty {
        Ty::Word(w) => *w > 0,
        Ty::Struct(_) if ty.signed().is_some() => true,
        Ty::Seq(ty) | Ty::Array(ty, _) => plain(ty, own),
        Ty::Opaque(name) => name == "str" || name == BIG,
        Ty::Tuple(ts) => ts.iter().all(|t| plain(t, own)),
        Ty::Struct(s) => own(s.eq, s.hash) && ty.parts().iter().all(|t| plain(t, own)),
        Ty::Enum(e) => (own(e.eq, e.hash) || e.name.starts_with("Option<")) && ty.parts().iter().all(|t| plain(t, own)),
        _ => false,
    }
}

fn text() -> Expr {
    Expr { ty: Ty::Opaque("str".into()), kind: Kind::Tuple(vec![]) }
}

fn unit() -> Expr {
    Expr::tuple(vec![])
}

/// One definition, with the slots of its parameters and of the result in `ensures`.
struct Read {
    short: String,
    signature: String,
    params: Vec<(String, Ty)>,
    slots: Vec<usize>,
    out: usize,
    way: Rc<Way>,
    /// Whether the body gives the truth of the clause on every path, and not the result.
    looped: bool,
    exported: Option<String>,
    requires: Vec<String>,
    contract: Vec<ContractClause>,
    ensures: String,
    clauses: Vec<(String, Expr)>,
    pre: Option<Expr>,
    post: Option<Expr>,
    body: Expr,
    meaning: Vec<String>,
    /// The parts of its parameters that the body writes.
    wrote: Vec<(usize, Vec<usize>)>,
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
    fn open(shared: &'s mut Shared<'a>, name: &str, text: &'a str) -> Result<Self> {
        let (ts, first) = tokens(text)?;
        let mut r = Reader {
            shared,
            space: String::new(),
            operations: BTreeMap::new(),
            ts,
            first,
            pos: 0,
            wrap: false,
            half: false,
            names: vec![],
            frames: vec![],
            fence: 0,
            either: false,
            denied: vec![],
            fitted: false,
            told: None,
            inside: false,
            ret: None,
            steps: vec![],
            check: None,
            changed: BTreeMap::new(),
            wrote: vec![],
            keeps: None,
            asks: false,
            given: vec![],
            starts: vec![],
            sunk: BTreeMap::new(),
            untyped: BTreeSet::new(),
            tests: vec![],
            receiver: None,
            said: vec![],
        };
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
        self.shared.slots += 1;
        self.shared.slots - 1
    }
    fn name(&mut self, text: &'a str, value: Expr) -> Result<()> {
        // An older name of that text stays, and counts again after this block.
        self.names.push(Name { text, value, says: None, alias: None });
        Ok(())
    }
    fn bind(&mut self, s: &'a str, ty: Ty) -> Result<usize> {
        let slot = self.slot();
        self.name(s, Expr::var(slot, ty))?;
        Ok(slot)
    }
    fn deeper(&mut self) -> Result<()> {
        self.shared.depth += 1;
        self.shared.steps += 1;
        ensure!(self.shared.depth <= DEPTH, "the definition is nested too deeply");
        ensure!(self.shared.steps <= 60_000, "the definition has too many paths");
        // One step of reading costs about as much as this many bindings of a proof.
        crate::circuit::spend(40)
    }

    /// Pass over a balanced group that starts here.
    fn group(&mut self) -> Result<()> {
        let mut level = 0i32;
        loop {
            // The second half of this token ends the type around this one.
            if level == 1 && self.peek() == ">>" {
                self.half = true;
                return Ok(());
            }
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
        let opaque = |r: &Self| Ok(Ty::Opaque(format!("{}{} in {}", spelling(&r.ts[start..r.pos]), if r.half { " >" } else { "" }, r.space)));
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
                ensure!(items.len() != 1, "unsupported type {}", spelling(&self.ts[start..self.pos]));
                Ok(Ty::Tuple(items))
            }
            "[" => {
                self.pos += 1;
                let ty = self.ty()?;
                if self.eat("]") {
                    return Ok(Ty::Seq(Rc::new(ty)));
                }
                if self.peek() == ";"
                    && self.ahead(2) == "]"
                    && let Ok(n) = self.ahead(1).replace('_', "").parse()
                {
                    self.pos += 3;
                    return Ok(Ty::Array(Rc::new(ty), n));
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
                if let Some(w) = signed_width(t) {
                    self.pos += 1;
                    return Ok(signed(w));
                }
                ensure!(is_name(t) && t != "fn", "unsupported Blood type {t:?}");
                if t == "str" {
                    self.pos += 1;
                    return Ok(Ty::Opaque("str".into()));
                }
                if t == "Option" && self.ahead(1) == "<" && matches!(self.reference(t)?, (_, Err(_))) {
                    self.pos += 2;
                    let ty = self.ty()?;
                    self.closing()?;
                    return Ok(option(ty));
                }
                if t == "Map" && self.ahead(1) == "<" && matches!(self.reference(t)?, (_, Err(_))) {
                    self.pos += 2;
                    let key = self.ty()?;
                    self.need(",")?;
                    let value = self.ty()?;
                    self.closing()?;
                    return Ok(Ty::Map(Rc::new((key, value))));
                }
                if t == "Vec" && self.ahead(1) == "<" && matches!(self.reference(t)?, (_, Err(_))) {
                    self.pos += 2;
                    let ty = self.ty()?;
                    self.closing()?;
                    return Ok(Ty::Seq(Rc::new(ty)));
                }
                let path = self.path()?;
                if path == "simd" && self.peek() == "<" {
                    self.need("<")?;
                    let of = self.take()?;
                    self.need(",")?;
                    let n = self.take()?.parse()?;
                    self.closing()?;
                    ensure!(of == "bool" || lanes(&format!("{of}x{n}")).is_some(), "unsupported vector of {of}");
                    return Ok(simd(of, n));
                }
                if self.peek() == "<" {
                    let inner = self.pos + 1;
                    self.group()?;
                    if matches!(path.as_str(), "Atomic" | "std.sync.Atomic") && self.reference(&path)?.1.is_err() {
                        let end = (self.pos, self.half);
                        (self.pos, self.half) = (inner, false);
                        let of = self.ty()?;
                        (self.pos, self.half) = end;
                        if let Ty::Word(_) = of {
                            return Ok(Ty::Opaque(format!("{ATOMIC}{of}>")));
                        }
                    }
                    if path == "Box" && self.reference(&path)?.1.is_err() {
                        return Ok(Ty::Opaque(BOXED.into()));
                    }
                    return opaque(self);
                }
                if let Some((of, n)) = path.strip_prefix("std.simd.").and_then(lanes)
                    && self.reference(&path)?.1.is_err()
                {
                    return Ok(simd(of, n));
                }
                if path == "Ordering" && self.reference(&path)?.1.is_err() {
                    return Ok(ordering());
                }
                if path == BIG && self.reference(&path)?.1.is_err() {
                    return Ok(Ty::Opaque(path));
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
        ensure!(self.shared.open.len() < 24, "definitions are nested too deeply");
        self.shared.open.push(name.to_owned());
        let read = Reader::open(self.shared, name, text).and_then(|mut r| r.declaration(name));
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
        let (mut eq, mut hash) = (false, false);
        while self.eat("@") {
            self.need("derive")?;
            self.need("(")?;
            while !self.eat(")") {
                let what = self.path()?;
                eq |= what == "Eq";
                hash |= what == "Hash";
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
            Ty::Struct(Rc::new(Struct { name: name.to_owned(), fields: self.fields()?, eq, hash }))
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
            Ty::Enum(Rc::new(Enum { name: name.to_owned(), variants, eq, hash }))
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
                    // These can't trap. A value without parts stands for one whose content is unknown.
                    let text = self.peek().starts_with('"') && !self.peek().contains('$') && matches!(self.ahead(1), "," | "}");
                    let filled = self.peek() == "["
                        && self.ahead(1).starts_with(|c: char| c.is_ascii_digit())
                        && self.ahead(2) == ";"
                        && self.ahead(4) == "]"
                        && matches!(self.ahead(5), "," | "}");
                    let map = (0..5).map(|i| self.ahead(i)).eq(["Map", ".", "new", "(", ")"])
                        && matches!(self.ahead(5), "," | "}")
                        && matches!(self.reference("Map")?, (_, Err(_)));
                    if matches!(ty, Ty::Array(..)) && filled {
                        default = Some(self.expr(1)?.resolve(&ty)?);
                    } else if matches!(ty, Ty::Opaque(_)) && (text || filled) || matches!(ty, Ty::Map(_)) && map {
                        default = Some(Expr { ty: ty.clone(), kind: Kind::Tuple(vec![]) });
                    } else if matches!(ty, Ty::Seq(_)) && self.peek() == "[" && self.ahead(1) == "]" {
                        default = Some(ty.zero());
                    }
                    if default.is_none() {
                        default = self.plain_default(&ty)?;
                    }
                    // Without a default here, a literal that leaves the field out is refused.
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

    /// A default without effects, or nothing. The place in the text stays.
    fn plain_default(&mut self, ty: &Ty) -> Result<Option<Expr>> {
        let (pos, half, steps, names) = (self.pos, self.half, self.steps.len(), self.names.len());
        let (open, depth) = (self.shared.open.len(), self.shared.depth);
        let value = self.sometimes(Reader::whole).and_then(|v| v.resolve(ty));
        let whole = matches!(self.peek(), "," | "}");
        (self.pos, self.half) = (pos, half);
        self.steps.truncate(steps);
        self.names.truncate(names);
        self.shared.open.truncate(open);
        self.shared.depth = depth;
        match value {
            Ok(value) if whole => Ok(Some(value)),
            Err(e) if e.is::<Needs>() => Err(e),
            _ => Ok(None),
        }
    }

    /// The body `{ for x in xs { if .. { return false } } true }`, as a condition on every element. Nothing if it is another one.
    fn condition(&mut self, way: &Way) -> Result<Option<Expr>> {
        let from = (self.pos, self.names.len(), self.check.take());
        let found = self.conditions(way);
        if !matches!(found, Ok(Some(_))) {
            self.names.truncate(from.1);
            (self.pos, self.check) = (from.0, from.2);
        }
        found
    }

    fn conditions(&mut self, way: &Way) -> Result<Option<Expr>> {
        if way.ret != BOOL || way.outcome.is_some() || !(self.eat("{") && self.eat("for")) || !is_name(self.peek()) || self.ahead(1) != "in" {
            return Ok(None);
        }
        let name = self.ident()?;
        self.need("in")?;
        let of = self.sometimes(Reader::whole)?;
        let Some(element) = of.ty.element().cloned() else { return Ok(None) };
        if !of.place() || !self.eat("{") {
            return Ok(None);
        }
        let slot = self.slot();
        self.name(name, Expr::var(slot, (*element).clone()))?;
        let mut all = Expr::truth(true);
        while self.eat("if") {
            let test = self.sometimes(Reader::whole)?.resolve(&BOOL)?;
            for t in ["{", "return", "false"] {
                if !self.eat(t) {
                    return Ok(None);
                }
            }
            self.eat(";");
            if !self.eat("}") {
                return Ok(None);
            }
            self.eat(";");
            all = all.binary("&&", Expr { ty: BOOL, kind: Kind::Unary("!".into(), Box::new(test)) })?;
        }
        if !self.eat("}") {
            return Ok(None);
        }
        self.eat(";");
        self.names.pop();
        if !(self.eat("true")
            && {
                self.eat(";");
                true
            }
            && self.eat("}")
            && self.pos == self.ts.len())
        {
            return Ok(None);
        }
        ensure!(all.quiet(), "unsupported condition on every element: it could trap");
        Ok(Some(Expr { ty: BOOL, kind: Kind::Every(slot, Box::new(of), Box::new(all)) }))
    }

    /// Ask for a condition on every element at any index.
    fn asked(&mut self, name: &str, clause: Expr) -> Result<Expr> {
        if !clause.every() {
            return Ok(clause);
        }
        if self.check.is_none() {
            bail!(Around(self.shared.open.last().cloned().unwrap_or_default()));
        }
        clause.each(&mut |slot, of, holds| {
            let any = self.fresh(format!("any index for {name}"), &Ty::Word(64));
            let at = Expr::var(any, Ty::Word(64));
            let inside = at.clone().binary("<", of.clone().len())?;
            let holds = Expr::choose(inside, Expr::bind(slot, of.at(at)?, holds), Expr::truth(true))?;
            // The model gives it just the elements that it needs from the clauses that hold here.
            Ok(Expr { ty: BOOL, kind: Kind::Unary("duty".into(), Box::new(holds)) })
        })
    }

    /// Read something that may not run. An effect in it would count even if it doesn't.
    fn sometimes(&mut self, read: impl FnOnce(&mut Self) -> Result<Expr>) -> Result<Expr> {
        let steps = self.steps.len();
        let value = read(self)?;
        ensure!(self.steps.len() == steps, "unsupported effect in a part that may not run");
        Ok(value)
    }

    /// The right side of `&&` or `||`. Its effects happen only if `a` is true, or false for `||`.
    fn perhaps(&mut self, a: &mut Expr, when: bool, min: u8) -> Result<Expr> {
        let (mark, before) = (self.steps.len(), self.names.clone());
        let b = self.expr(min)?;
        if self.steps.len() == mark {
            return Ok(b);
        }
        let steps = self.steps.split_off(mark);
        let slot = self.slot();
        let left = Expr::var(slot, BOOL);
        self.steps.push(Step::Let(slot, std::mem::replace(a, left.clone()).resolve(&BOOL)?));
        let runs = if when { left } else { Expr { ty: BOOL, kind: Kind::Unary("!".into(), Box::new(left)) } };
        self.only(steps, before, runs)?;
        Ok(b)
    }

    /// Take these steps, and the changes of names since `before`, only if `runs` is true.
    fn only(&mut self, steps: Vec<Step>, before: Vec<Name<'a>>, runs: Expr) -> Result<()> {
        for step in steps {
            self.steps.push(match step {
                Step::Let(slot, init) => {
                    let none = init.ty.zero();
                    Step::Let(slot, Expr::choose(runs.clone(), init, none)?)
                }
                Step::Leave(test, with) => Step::Leave(runs.clone().binary("&&", test)?, with),
                Step::Assert(holds) => Step::Assert(Expr::choose(runs.clone(), holds, Expr::truth(true))?),
            });
        }
        for (i, old) in before.into_iter().enumerate().take(self.names.len()) {
            let same = match (&old.value.kind, &self.names[i].value.kind) {
                (Kind::Var(a), Kind::Var(b)) => a == b,
                (_, Kind::Var(_)) => false,
                _ => true,
            };
            if !same {
                let value = Expr::choose(runs.clone(), self.names[i].value.clone(), old.value)?;
                let slot = self.slot();
                self.names[i].value = Expr::var(slot, value.ty.clone());
                self.names[i].says = None;
                self.steps.push(Step::Let(slot, value));
            }
        }
        Ok(())
    }

    /// Put the effects since `mark` before this value.
    fn flush(&mut self, mark: usize, value: Expr) -> Result<Expr> {
        let mut value = value;
        for step in self.steps.split_off(mark).into_iter().rev() {
            value = match step {
                Step::Let(slot, init) => Expr::bind(slot, init, value),
                Step::Leave(test, with) => Expr::choose(test, with, value)?,
                Step::Assert(holds) => Expr::assert(holds, value),
            };
        }
        Ok(value)
    }

    /// These values came before the steps since `mark`. If one of those can leave, the traps of the values still count.
    fn keep<'e>(&mut self, mark: usize, earlier: impl IntoIterator<Item = &'e mut Expr>) -> Result<()> {
        if !self.steps[mark..].iter().any(|s| matches!(s, Step::Leave(..))) {
            return Ok(());
        }
        let mut lets = vec![];
        let mut open = earlier.into_iter().collect::<Vec<_>>();
        open.reverse();
        while let Some(e) = open.pop() {
            if matches!(e.kind, Kind::Lit(_) | Kind::Var(_)) {
                continue;
            }
            if e.ty.open() {
                match &mut e.kind {
                    Kind::Open(_, given) => open.extend(given.iter_mut().rev().map(|(_, e)| e)),
                    Kind::Tuple(items) | Kind::List(items) => open.extend(items.iter_mut().rev()),
                    _ => bail!("a value before ? needs a type"),
                }
                continue;
            }
            let slot = self.slot();
            let place = Expr::var(slot, e.ty.clone());
            lets.push(Step::Let(slot, std::mem::replace(e, place)));
        }
        self.steps.splice(mark..mark, lets);
        Ok(())
    }

    /// What the function gives here: its result, and the present values of its `mut` parameters.
    ///
    /// Each `defer` runs after the result, the last one first, and before the clause is asked.
    fn leave(&mut self, way: &Way, outcome: Expr) -> Result<Expr> {
        let defers = self.frames.first().map(|f| f.defers.clone()).unwrap_or_default();
        if defers.is_empty() {
            return self.left(way, outcome);
        }
        let (mark, pos, names) = (self.steps.len(), self.pos, self.names.clone());
        let slot = self.slot();
        let place = Expr::var(slot, outcome.ty.clone());
        self.steps.push(Step::Let(slot, outcome));
        let ret = self.ret.take();
        for (at, count) in defers.into_iter().rev() {
            // Names that came later mean nothing in the block.
            let later = self.names.split_off(count);
            self.pos = at;
            self.deferred()?;
            self.names.truncate(count);
            self.names.extend(later);
        }
        self.ret = ret;
        let all = self.left(way, place)?;
        (self.pos, self.names) = (pos, names);
        self.flush(mark, all)
    }

    /// The block of a `defer`: assignments, and calls without a value.
    fn deferred(&mut self) -> Result<()> {
        self.need("{")?;
        while !self.eat("}") {
            if self.assigns() {
                let (old, spot) = self.target()?;
                self.need("=")?;
                ensure!(spot.1.iter().all(|at| matches!(at, At::Part(_))), "unsupported assignment in a defer");
                self.eat("move");
                let value = self.whole()?.resolve(&old.ty)?;
                self.change(&spot, value)?;
            } else {
                ensure!(!matches!(self.peek(), "let" | "if" | "match"), "unsupported {} in a defer", self.peek());
                let value = self.whole()?;
                ensure!(value.ty == unit().ty, "unsupported value in a defer");
                let slot = self.slot();
                self.steps.push(Step::Let(slot, value));
            }
            self.eat(";");
        }
        Ok(())
    }

    fn left(&self, way: &Way, outcome: Expr) -> Result<Expr> {
        let all = self.whole_result(way, outcome);
        let Some(check) = &self.check else { return Ok(all) };
        let mut then = check.1.clone().unwrap_or(Expr::truth(true));
        if let Some((slots, parts)) = &self.keeps {
            for &i in &way.muts {
                let now = &self.names[i].value;
                then = unchanged(now, &Expr::var(slots[i], now.ty.clone()), &of_one(parts, i), then)?;
            }
        }
        Ok(Expr::bind(check.0, all, then))
    }

    fn whole_result(&self, way: &Way, outcome: Expr) -> Expr {
        if way.muts.is_empty() {
            return outcome;
        }
        let last = way.muts.iter().map(|&i| self.names[i].value.clone());
        Expr { ty: way.full.clone(), kind: Kind::Tuple(std::iter::once(outcome).chain(last).collect()) }
    }

    fn finish(&mut self, way: &Way, value: Expr) -> Result<Expr> {
        let value = value.resolve(&way.ret)?;
        let outcome = if let Some(all) = &way.outcome { all.build("Ok", vec![(None, value)])? } else { value };
        self.leave(way, outcome)
    }

    /// The value at the end of a block. At the end of the function it is the result.
    fn ending(&mut self, value: Expr) -> Result<Expr> {
        if let Some(sink) = self.frames.last().and_then(|f| f.sink.clone()) {
            return self.sink(&sink, value);
        }
        if let Some(way) = self.ret.clone() { self.finish(&way, value) } else { Ok(value) }
    }

    fn failure(&mut self, way: &Way, error: Expr) -> Result<Expr> {
        let all = way.outcome.as_ref().context("a failure in a function that has none")?;
        let fits = |ty: &Ty| match (&error.kind, ty) {
            (Kind::Open(name, _), Ty::Enum(e)) => e.index(name).is_ok(),
            _ => error.ty == *ty,
        };
        let mut kinds = all.variants[1..].iter().filter(|(_, fields)| fits(&fields[0].ty));
        let (Some((name, _)), None) = (kinds.next(), kinds.next()) else { bail!("unsupported failure {}", error.ty) };
        let outcome = all.build(name, vec![(None, error)])?;
        self.leave(way, outcome)
    }

    /// The value of a call that can fail, or of an `Option`, and whether it is there.
    fn success(&mut self, a: &Expr) -> Result<(Expr, Expr)> {
        let Ty::Enum(e) = &a.ty else { bail!("unsupported ? on {}", a.ty) };
        let index = if e.name.starts_with(OUTCOME) {
            0
        } else {
            ensure!(e.name.starts_with("Option<"), "unsupported ? on {}", a.ty);
            1
        };
        let tag = Expr { ty: TAG, kind: Kind::Lit(index as u64) };
        Ok((a.clone().part(0)?.binary("==", tag)?, a.clone().part(index + 1)?.part(0)?))
    }

    /// `a?` leaves the function without the value.
    fn propagate(&mut self, a: Expr) -> Result<Expr> {
        let way = self.ret.clone().context("unsupported ? inside an expression")?;
        let slot = self.slot();
        let place = Expr::var(slot, a.ty.clone());
        self.steps.push(Step::Let(slot, a));
        let (there, value) = self.success(&place)?;
        let Ty::Enum(e) = &place.ty else { bail!("unsupported ?") };
        let with = if e.name.starts_with(OUTCOME) {
            let mut all: Option<Expr> = None;
            for i in (1..e.variants.len()).rev() {
                let one = self.failure(&way, place.clone().part(i + 1)?.part(0)?)?;
                all = Some(if let Some(rest) = all {
                    let tag = Expr { ty: TAG, kind: Kind::Lit(i as u64) };
                    Expr::choose(place.clone().part(0)?.binary("==", tag)?, one, rest)?
                } else {
                    one
                });
            }
            all.context("a failure without a type")?
        } else {
            ensure!(matches!(&way.ret, Ty::Enum(e) if e.name.starts_with("Option<")), "unsupported ? on an Option");
            self.finish(&way, Expr { ty: Ty::Variant, kind: Kind::Open("None".into(), vec![]) })?
        };
        let absent = Expr { ty: BOOL, kind: Kind::Unary("!".into(), Box::new(there)) };
        self.steps.push(Step::Leave(absent, with));
        Ok(value)
    }

    /// `a ?? b`, alone. Blood gives it the loosest place, so an operator beside it would need care.
    fn default(&mut self, a: Expr) -> Result<Expr> {
        self.pos += 2;
        let slot = self.slot();
        let place = Expr::var(slot, a.ty.clone());
        let (there, value) = self.success(&place)?;
        let absent = Expr { ty: BOOL, kind: Kind::Unary("!".into(), Box::new(there.clone())) };
        let alone = |r: &Self| prec(r.peek()) == 0 && !matches!(r.peek(), "is" | "?");
        if self.ret.is_some() && self.peek() == "{" && matches!(self.ahead(1), "return" | "fail" | "break" | "continue") {
            let (names, frames, end) = (self.names.clone(), self.frames.clone(), self.close(self.pos)?);
            // This block only leaves, so it goes on nowhere.
            let with = self.arm(Some(self.ts.len()), names.len())?;
            (self.names, self.frames, self.pos) = (names, frames, end + 1);
            ensure!(alone(self), "unsupported operator beside ??");
            self.steps.push(Step::Let(slot, a));
            self.steps.push(Step::Leave(absent, with));
            return Ok(value);
        }
        let (mark, before) = (self.steps.len(), self.names.clone());
        let other = self.expr(PREFIX)?;
        ensure!(alone(self), "unsupported operator beside ??");
        let steps = self.steps.split_off(mark);
        if steps.is_empty() {
            return Ok(Expr::bind(slot, a, Expr::choose(there, value, other)?));
        }
        self.steps.push(Step::Let(slot, a));
        self.only(steps, before, absent)?;
        Expr::choose(there, value, other)
    }

    /// A local, or a part of one, that a call can change.
    fn target(&mut self) -> Result<(Expr, Spot)> {
        let begin = self.pos;
        let name = self.ident()?;
        let index = self.names.iter().rposition(|n| n.text == name).with_context(|| format!("unsupported mut argument {name}"))?;
        let (index, mut path) = self.behind(index);
        let mut value = self.present(&(index, path.clone()))?;
        loop {
            if !self.first[self.pos] && self.peek() == "[" {
                let bracket = self.pos;
                let mut depth = 0;
                let mut sliced = false;
                for i in bracket..self.ts.len() {
                    match self.ts[i] {
                        "(" | "[" | "{" => depth += 1,
                        ")" | "]" | "}" => depth -= 1,
                        "." if depth == 1 => sliced |= self.ts.get(i + 1) == Some(&"."),
                        _ => {}
                    }
                    if depth == 0 {
                        break;
                    }
                }
                if sliced {
                    break;
                }
                self.pos += 1;
                let index = self.whole()?.resolve(&Ty::Word(64))?;
                self.need("]")?;
                self.within((begin, bracket), (bracket + 1, self.pos - 1));
                value = value.at(index.clone())?;
                path.push(At::Item(index));
                continue;
            }
            if !self.eat(".") {
                break;
            }
            {
                value = value.field(self.take()?)?;
                if let Kind::Field(_, i) = value.kind {
                    path.push(At::Part(i));
                }
            }
        }
        Ok((value, (index, path)))
    }

    /// The place that a name stands for.
    fn behind(&self, index: usize) -> Spot {
        self.names[index].alias.clone().unwrap_or((index, vec![]))
    }

    /// What a place holds now.
    fn present(&self, (index, path): &Spot) -> Result<Expr> {
        self.names[*index].value.clone().along(path)
    }

    /// A copy of the name stands for the value, so the value is written only once.
    fn named_value(&mut self, value: Expr) -> Expr {
        let (slot, ty) = (self.slot(), value.ty.clone());
        self.steps.push(Step::Let(slot, value));
        Expr::var(slot, ty)
    }

    /// Give a local, or a part of it, another value from here on.
    fn change(&mut self, spot: &Spot, value: Expr) -> Result<()> {
        self.replace(spot, value, &[vec![]])
    }

    /// The same, where only these parts of the new value can differ from the old one.
    fn replace(&mut self, (index, path): &Spot, value: Expr, parts: &[Vec<usize>]) -> Result<()> {
        ensure!(*index >= self.fence, "unsupported assignment to {} inside an expression", self.names[*index].text);
        let mut whole = vec![];
        let mut ty = self.names[*index].value.ty.clone();
        let mut ends = false;
        for at in path {
            let At::Part(i) = at else {
                ends = true;
                break;
            };
            if !matches!(ty, Ty::Struct(_) | Ty::Tuple(_)) {
                ends = true;
                break;
            }
            whole.push(*i);
            ty = ty.parts()[*i].clone();
        }
        if ends {
            self.wrote.push((*index, whole));
        } else {
            self.wrote.extend(parts.iter().map(|part| (*index, [&whole[..], part].concat())));
        }
        let value = self.names[*index].value.clone().with(path, value)?;
        let slot = self.slot();
        self.names[*index].value = Expr::var(slot, value.ty.clone());
        self.names[*index].says = None;
        self.steps.push(Step::Let(slot, value));
        Ok(())
    }

    /// An expression whose patterns bind names only inside it.
    fn whole(&mut self) -> Result<Expr> {
        let names = self.names.len();
        let e = self.expr(1)?;
        self.names.truncate(names);
        Ok(e)
    }

    /// The names of a pattern hold where Blood says so. If `x is P` or an `&&` with it is true, they hold after `&&`
    /// and in the first arm. If `!(x is P)` or an `||` with it is false, they hold after `||`. No `!` of anything else
    /// passes a name on. Everywhere else the same name stands for something outside.
    fn expr(&mut self, min: u8) -> Result<Expr> {
        self.deeper()?;
        let names = self.names.len();
        let through = matches!(self.peek(), "(" | "!");
        // The next arm of a match can begin with a dot, so nothing follows a block.
        let block = matches!(self.peek(), "if" | "match" | "{");
        let mut spot = self.names.iter().rposition(|n| n.text == self.peek()).map(|index| self.behind(index));
        let begin = self.pos;
        let mut a = self.atom()?;
        let after = self.pos;
        if !through {
            (self.denied, self.fitted) = (vec![], false);
        }
        loop {
            if block {
                break;
            }
            // On a new line `.Name` is a variant, and starts the next expression.
            let variant = self.peek() == "." && self.first[self.pos] && self.ahead(1).starts_with(|c: char| c.is_ascii_uppercase());
            if variant || self.peek() == "." && self.ahead(1) == "." {
                break;
            }
            if self.eat(".") {
                self.receiver = self.say(begin, self.pos - 1);
                a = self.member(a, &mut spot)?;
            } else if self.peek() == "?" && self.ahead(1) != "?" {
                self.pos += 1;
                a = self.propagate(a)?;
                spot = None;
            } else if a.ty.element().is_some() && !self.first.get(self.pos).is_none_or(|f| *f) && self.eat("[") {
                let mark = self.steps.len();
                let bracket = self.pos - 1;
                let index = if self.peek() == "." { Expr::number(0) } else { self.whole()? };
                if self.peek() == "." {
                    self.keep(mark, [&mut a])?;
                    a = self.slice(a, index, (begin, bracket))?;
                    spot = None;
                    continue;
                }
                self.need("]")?;
                self.within((begin, bracket), (bracket + 1, self.pos - 1));
                self.keep(mark, [&mut a])?;
                let index = index.resolve(&Ty::Word(64))?;
                if let Some((_, path)) = &mut spot {
                    path.push(At::Item(index.clone()));
                }
                a = a.at(index)?;
            } else {
                break;
            }
        }
        if self.pos != after {
            (self.denied, self.fitted) = (vec![], false);
            self.names.truncate(names);
        }
        loop {
            let op = self.peek();
            if op == "is" && min <= IS {
                let told = self.say(begin, self.pos).map(wrap);
                self.pos += 1;
                self.names.truncate(names);
                a = self.is(a, told)?;
                (self.denied, self.fitted) = (vec![], true);
            } else if op == "?" && min <= 1 {
                a = self.default(a)?;
                self.names.truncate(names);
                (self.denied, self.fitted) = (vec![], false);
            } else if prec(op) >= min {
                self.pos += 1;
                if op != "&&" {
                    self.names.truncate(names);
                }
                let mut denied = std::mem::take(&mut self.denied);
                if op == "||" {
                    self.names.extend(denied.iter().cloned());
                }
                let next = prec(op) + 1;
                let at = self.pos - 1;
                let mark = self.steps.len();
                let b = if matches!(op, "&&" | "||") {
                    let (test, before) = (self.say(begin, at), self.tests.len());
                    self.tests.extend(test.map(|t| (t, op == "&&")));
                    let b = self.perhaps(&mut a, op == "&&", next);
                    self.tests.truncate(before);
                    b?
                } else {
                    self.expr(next)?
                };
                self.keep(mark, [&mut a])?;
                let more = std::mem::take(&mut self.denied);
                self.fitted = false;
                if op != "&&" {
                    self.names.truncate(names);
                }
                if op == "||" {
                    denied.extend(more);
                    self.denied = denied;
                }
                a = if self.wrap { self.wrapped(a, op, b)? } else { self.compared(a, op, b)? };
                self.fits_word(op, &a.ty, (begin, at), (at + 1, self.pos));
            } else {
                break;
            }
        }
        self.shared.depth -= 1;
        Ok(a)
    }

    /// The highest value of a count that ends before this, and what has to hold for there to be one.
    fn highest(&self, from: Option<String>, to: (usize, usize), closed: bool) -> Option<(String, Option<(String, bool)>)> {
        let to = self.say(to.0, to.1)?;
        let op = if closed { "<=" } else { "<" };
        let test = from.map(|from| (format!("{} {op} {}", wrap(from), wrap(to.clone())), true));
        let top = match to.parse::<u64>() {
            _ if closed => wrap(to),
            Ok(n) => n.saturating_sub(1).to_string(),
            Err(_) => format!("({} - 1)", wrap(to)),
        };
        Some((format!("{TURN}{top}"), test))
    }

    /// These words in terms of the parameters as they came in. Nothing if a contract can't say it.
    fn say(&self, from: usize, to: usize) -> Option<String> {
        let mut all = String::new();
        let mut prev = "";
        for (i, &t) in self.ts.iter().enumerate().take(to).skip(from) {
            let next = self.ts.get(i + 1).copied().unwrap_or("");
            let mut word = t.to_owned();
            if prev == "." {
                let reads = t.starts_with("to_") || matches!(t, "len" | "is_empty" | "popcount" | "trailing_zeros" | "leading_zeros");
                if next == "(" && !reads && !t.starts_with(|c: char| c.is_ascii_uppercase()) {
                    all.push(LOOSE);
                }
            } else if let Some(n) = self.names.iter().rfind(|n| n.text == t) {
                word = n.says.clone()?;
            } else if is_name(t) && !matches!(t, "true" | "false" | "is") {
                // Only a constant that the caller sees under the same name.
                let near = self.shared.open.first()?.strip_prefix(&self.space).is_some_and(|rest| self.space.is_empty() || rest.starts_with('.'));
                if next == "(" && near && !KEYWORDS.contains(&t) {
                    all.push(LOOSE);
                } else if next == "." && near && self.ts.get(i + 2).is_some_and(|t| t.starts_with(|c: char| c.is_ascii_uppercase())) {
                    // The type of a variant.
                } else if next == "(" || next == "." || !near || t.bytes().any(|b| b.is_ascii_lowercase()) {
                    return None;
                }
            } else if !t.as_bytes()[0].is_ascii_digit() && !matches!(t, "(" | ")" | "[" | "]" | "." | "!" | "~" | "," | "_" | "is") && prec(t) == 0 {
                return None;
            }
            let variant = t == "." && (prec(prev) > 0 || prev == "is");
            let tight = all.is_empty()
                || !variant && matches!(t, "." | ")" | "]" | ",")
                || matches!(prev, "." | "(" | "[" | "!" | "~")
                || matches!(t, "(" | "[") && (is_name(prev) || matches!(prev, ")" | "]"));
            if !tight {
                all.push(' ');
            }
            all.push_str(&word);
            prev = t;
        }
        Some(all)
    }

    fn want(&mut self, text: String) {
        self.shared.wants.push(Want { tests: self.tests.clone(), text });
    }

    /// An index has to be below the length.
    fn within(&mut self, sequence: (usize, usize), index: (usize, usize)) {
        if let (Some(v), Some(i)) = (self.say(sequence.0, sequence.1), self.say(index.0, index.1)) {
            if unmarked(&i).1 > 0 {
                // Often all that an index with a mask needs, and shorter.
                self.want(format!("{TURN}{} > 0", length(&v)));
            }
            self.want(format!("{} < {}", wrap(i), length(&v)));
        }
    }

    /// What keeps this operator from a trap, for words of this type.
    fn fits_word(&mut self, op: &str, ty: &Ty, a: (usize, usize), b: (usize, usize)) {
        if self.wrap && !matches!(op, "/" | "%") {
            return;
        }
        let (Ty::Word(w @ 2..), Some(a), Some(b)) = (ty, self.say(a.0, a.1), self.say(b.0, b.1)) else { return };
        if matches!(op, "/" | "%") {
            if b.parse::<u64>().is_err() {
                self.want(format!("{} != 0", wrap(b)));
            }
            return;
        }
        let most = u64::MAX >> (64 - w);
        let number = |s: &str| s.parse::<u64>().ok();
        let want = match (op, number(&a), number(&b)) {
            ("+", None, Some(n)) if n <= most => format!("{} <= {}", wrap(a), most - n),
            ("+", Some(n), None) if n <= most => format!("{} <= {}", wrap(b), most - n),
            ("+", None, None) => format!("{} <= {most} - {}", wrap(a), wrap(b)),
            ("-", _, _) => format!("{} <= {}", wrap(b), wrap(a)),
            ("*", None, Some(n)) if n > 0 => format!("{} <= {}", wrap(a), most / n),
            ("*", Some(n), None) if n > 0 => format!("{} <= {}", wrap(b), most / n),
            ("<<" | ">>", _, None) => format!("{} < {w}", wrap(b)),
            _ => return,
        };
        self.want(want);
    }

    /// An operator in the body of a function with `@overflow(wrap)`.
    fn wrapped(&mut self, a: Expr, op: &str, mut b: Expr) -> Result<Expr> {
        if a.ty.signed().or(b.ty.signed()).is_some() {
            return self.integers(a, op, b, true);
        }
        if matches!(&a.ty, Ty::Opaque(name) if name.starts_with(SIMD)) {
            return self.compared(a, op, b);
        }
        let op = match op {
            "+" => "wrapping_add",
            "-" => "wrapping_sub",
            "*" => "wrapping_mul",
            "<<" | ">>" => {
                let w = a.word()?;
                ensure!(w > 1, "a shift that wraps needs a word of known width");
                b = match b.kind {
                    Kind::Lit(n) => Expr { ty: b.ty, kind: Kind::Lit(n % u64::from(w)) },
                    _ => b.binary("&", Expr::number(u64::from(w) - 1))?,
                };
                op
            }
            _ => op,
        };
        self.compared(a, op, b)
    }

    /// An operator between two values. Whether two sequences or strings are equal stays open.
    fn compared(&mut self, a: Expr, op: &str, b: Expr) -> Result<Expr> {
        let ty = if a.ty.open() { b.ty.clone() } else { a.ty.clone() };
        if ty.signed().is_some() {
            return self.integers(a, op, b, false);
        }
        if let Ty::Opaque(name) = &ty
            && let Some(of) = name.strip_prefix(SIMD)
        {
            let (of, n) = of.trim_end_matches('>').split_once(", ").context("a SIMD vector")?;
            let result = match op {
                "&" | "|" | "^" => ty.clone(),
                "==" | "!=" | "<" | "<=" | ">" | ">=" if of != "bool" => simd("bool", n.parse()?),
                _ => bail!("unsupported {op} of {ty}"),
            };
            for one in [a, b] {
                let slot = self.slot();
                let one = one.resolve(&ty)?;
                self.steps.push(Step::Let(slot, one));
            }
            return self.any(&format!("{op} of {ty}"), &result);
        }
        let exact = matches!(b.kind, Kind::Lit(n) if n.is_power_of_two());
        if matches!((op, &ty), ("/" | "%", Ty::Word(0 | 2..))) && !exact {
            return self.quotient(a, op, b);
        }
        if !matches!(op, "==" | "!=") || ty.open() || ty.comparable() || !plain(&ty, &|eq, _| eq) {
            return a.binary(op, b);
        }
        for one in [a, b] {
            let slot = self.slot();
            let one = one.resolve(&ty)?;
            self.steps.push(Step::Let(slot, one));
        }
        self.any(&format!("{op} of {ty}"), &BOOL)
    }

    /// `/` and `%` by any divisor. Box knows only how large the result can be, and that zero traps.
    fn quotient(&mut self, a: Expr, op: &str, b: Expr) -> Result<Expr> {
        let ty = if a.ty.open() { b.ty.clone() } else { a.ty.clone() };
        if let (Kind::Lit(a), Kind::Lit(b @ 1..)) = (&a.kind, &b.kind) {
            let value = Expr::number(if op == "/" { a / b } else { a % b });
            return if ty.open() { Ok(value) } else { value.resolve(&ty) };
        }
        ensure!(ty != Ty::Word(0), "{op} needs a type");
        let (a, b) = (a.resolve(&ty)?, b.resolve(&ty)?);
        let divisor = if let Kind::Lit(n) = b.kind { Some(n) } else { None };
        let slots = [self.slot(), self.slot()];
        self.steps.extend([Step::Let(slots[0], a), Step::Let(slots[1], b)]);
        let [a, b] = slots.map(|slot| Expr::var(slot, ty.clone()));
        let lit = |n: u64| Expr { ty: ty.clone(), kind: Kind::Lit(n) };
        if divisor.is_none_or(|n| n == 0) {
            self.steps.push(Step::Assert(b.clone().binary("!=", lit(0))?));
        }
        let some = self.any(&format!("{op} of {ty}"), &ty)?;
        // After the zero check, a smaller dividend is its own remainder and
        // has quotient zero. Otherwise every remainder is below the dividend.
        // Keeping the first reading small matters for indexing by i % v.len().
        if divisor.is_none() {
            self.shared.variable_divisor = true;
            if self.shared.tight {
                let smaller = a.clone().binary("<", b.clone())?;
                if op == "%" {
                    let rest = Expr::choose(some.clone().binary("<", b)?, some, lit(0))?;
                    return Expr::choose(smaller, a, rest);
                }
                let quotient = Expr::choose(some.clone().binary("<=", a.clone())?, some, a)?;
                return Expr::choose(smaller, lit(0), quotient);
            }
        }
        if op == "%" {
            return Expr::choose(some.clone().binary("<", b)?, some, lit(0));
        }
        let some = Expr::choose(some.clone().binary("<=", a.clone())?, some, a)?;
        let Some(n) = divisor.filter(|n| *n > 0) else { return Ok(some) };
        let most = lit((u64::MAX >> (64 - lit(0).word()?)) / n);
        let slot = self.slot();
        self.steps.push(Step::Let(slot, some));
        let some = Expr::var(slot, ty);
        Expr::choose(some.clone().binary("<=", most.clone())?, some, most)
    }

    /// `saturating_add` and `saturating_sub` of two unsigned words of one width, by the code of Blood's library:
    /// `let s = a.wrapping_add(b)` and then `if s < a { MAX } else { s }`, and `if a > b { a - b } else { 0 }`.
    fn saturating(&mut self, add: bool, a: Expr, b: Expr) -> Result<Expr> {
        let (ty, w) = (a.ty.clone(), a.word()?);
        let (x, y) = (self.slot(), self.slot());
        let [p, q] = [x, y].map(|slot| Expr::var(slot, ty.clone()));
        let lit = |n: u64| Expr { ty: ty.clone(), kind: Kind::Lit(n) };
        let all = if add {
            let s = self.slot();
            let sum = Expr::var(s, ty.clone());
            let most = lit(u64::MAX >> (64 - w));
            Expr::bind(s, p.clone().binary("wrapping_add", q)?, Expr::choose(sum.clone().binary("<", p)?, most, sum)?)
        } else {
            // Where the first is the larger, the difference can't trap.
            Expr::choose(p.clone().binary(">", q.clone())?, p.binary("wrapping_sub", q)?, lit(0))?
        };
        Ok(Expr::bind(x, a, Expr::bind(y, b, all)))
    }

    /// An operator between two signed integers, over their bits. The first operand runs first.
    fn integers(&mut self, a: Expr, op: &str, b: Expr, wrap: bool) -> Result<Expr> {
        let ty = if a.ty.open() { b.ty.clone() } else { a.ty.clone() };
        let w = ty.signed().context("expected a signed integer")?;
        ensure!(!matches!(op, "<<" | ">>" | "/" | "%"), "unsupported {op} of {ty}");
        let (a, b) = (a.resolve(&ty)?, b.resolve(&ty)?);
        if matches!(op, "==" | "!=") {
            return a.binary(op, b);
        }
        let sign = || Expr { ty: Ty::Word(w), kind: Kind::Lit(1 << (w - 1)) };
        let zero = || Expr { ty: Ty::Word(w), kind: Kind::Lit(0) };
        let whole = |bits: Expr| Expr { ty: ty.clone(), kind: Kind::Tuple(vec![bits]) };
        let slots = [self.slot(), self.slot()];
        let [x, y] = slots.map(|slot| move || Expr::var(slot, Ty::Word(w)));
        let value = match op {
            // With the sign turned over the order is the one of the bits.
            "<" | "<=" | ">" | ">=" => x().binary("^", sign())?.binary(op, y().binary("^", sign())?)?,
            "&" | "|" | "^" | "wrapping_add" | "wrapping_sub" | "wrapping_mul" => whole(x().binary(op, y())?),
            "+" | "-" | "*" if wrap => {
                let op = ["wrapping_add", "wrapping_sub", "wrapping_mul"]["+-*".find(op).context("an operator")?];
                whole(x().binary(op, y())?)
            }
            "+" | "-" => {
                let slot = self.slot();
                let r = || Expr::var(slot, Ty::Word(w));
                // It leaves the range only if the sign of the result fits neither operand.
                let (sum, off) = if op == "+" {
                    (x().binary("wrapping_add", y())?, x().binary("^", r())?.binary("&", y().binary("^", r())?)?)
                } else {
                    (x().binary("wrapping_sub", y())?, x().binary("^", y())?.binary("&", x().binary("^", r())?)?)
                };
                let fits = off.binary("&", sign())?.binary("==", zero())?;
                Expr::bind(slot, sum, Expr::assert(fits, whole(r())))
            }
            "*" if w < 64 => {
                let slot = self.slot();
                let product = self.extended(x(), 2 * w)?.binary("wrapping_mul", self.extended(y(), 2 * w)?)?;
                let r = || Expr::var(slot, Ty::Word(2 * w));
                let fits = self.extended(r().cast(w), 2 * w)?.binary("==", r())?;
                Expr::bind(slot, product, Expr::assert(fits, whole(r().cast(w))))
            }
            "*" => whole(self.signed_product(&a, &b, x(), y())?),
            _ => bail!("unsupported {op} of {ty}"),
        };
        Ok(Expr::bind(slots[0], a.part(0)?, Expr::bind(slots[1], b.part(0)?, value)))
    }

    /// The bits of a signed integer in another width.
    fn extended(&mut self, bits: Expr, to: u8) -> Result<Expr> {
        let w = bits.word()?;
        if to <= w {
            return Ok(if to == w { bits } else { bits.cast(to) });
        }
        let slot = self.slot();
        let x = || Expr::var(slot, Ty::Word(w));
        let lit = |ty: u8, n: u64| Expr { ty: Ty::Word(ty), kind: Kind::Lit(n) };
        let high = (u64::MAX >> (64 - to)) & !(u64::MAX >> (64 - w));
        let negative = x().binary("&", lit(w, 1 << (w - 1)))?.binary("!=", lit(w, 0))?;
        let value = Expr::choose(negative, x().cast(to).binary("|", lit(to, high))?, x().cast(to))?;
        Ok(Expr::bind(slot, bits, value))
    }

    /// A method of a signed integer.
    fn integer(&mut self, method: &str, a: Expr, w: u8) -> Result<Expr> {
        let value = if let Some(dest) = method.strip_prefix("to_") {
            let bits = a.part(0)?;
            if let Some(to) = signed_width(dest) {
                Expr { ty: signed(to), kind: Kind::Tuple(vec![self.extended(bits, to)?]) }
            } else {
                let to = width(dest).filter(|to| *to > 1).with_context(|| format!("unsupported method {method} of i{w}"))?;
                self.extended(bits, to)?
            }
        } else {
            ensure!(matches!(method, "wrapping_add" | "wrapping_sub" | "wrapping_mul"), "unsupported method {method} of i{w}");
            let mark = self.steps.len();
            let b = self.whole()?;
            let mut a = a;
            self.keep(mark, [&mut a])?;
            self.integers(a, method, b, true)?
        };
        self.eat(",");
        self.need(")")?;
        Ok(value)
    }

    /// How many bits are on: add neighbours, then pairs, and so on.
    fn ones(&mut self, a: Expr, w: u8) -> Result<Expr> {
        let ty = a.ty.clone();
        let lit = |n: u64| Expr { ty: ty.clone(), kind: Kind::Lit(n & (u64::MAX >> (64 - w))) };
        let masks = [0x5555_5555_5555_5555, 0x3333_3333_3333_3333, 0x0f0f_0f0f_0f0f_0f0f, 0x00ff_00ff_00ff_00ff, 0x0000_ffff_0000_ffff, 0xffff_ffff];
        let mut lets = vec![(self.slot(), a)];
        for (i, mask) in masks.into_iter().enumerate().take(w.ilog2() as usize) {
            let x = Expr::var(lets[i].0, ty.clone());
            let low = x.clone().binary("&", lit(mask))?;
            let high = x.binary(">>", Expr::number(1 << i))?.binary("&", lit(mask))?;
            lets.push((self.slot(), low.binary("wrapping_add", high)?));
        }
        let last = Expr::var(lets[lets.len() - 1].0, ty.clone());
        Ok(lets.into_iter().rev().fold(last, |value, (slot, init)| Expr::bind(slot, init, value)))
    }

    /// Nothing reads a string, so it has no parts. The values in it are still computed.
    fn string(&mut self, t: &'a str) -> Result<Expr> {
        let mut rest = &t[1..t.len() - 1];
        let mut parts = vec![];
        while let Some(at) = rest.find(['$', '\\']) {
            let next = &rest[at + 1..];
            if rest.as_bytes()[at] == b'\\' || next.starts_with('$') {
                let skipped = next.chars().next().map_or(0, char::len_utf8);
                rest = &next[skipped..];
                continue;
            }
            let (code, len) = if next.starts_with('{') {
                let len = braced(next)?;
                (&next[1..len - 1], len)
            } else {
                let len = next.bytes().take_while(|c| c.is_ascii_alphanumeric() || *c == b'_').count();
                ensure!(is_name(&next[..len]), "unsupported string");
                (&next[..len], len)
            };
            let mark = self.steps.len();
            let part = self.embedded(code)?;
            self.keep(mark, &mut parts)?;
            parts.push(part);
            rest = &next[len..];
        }
        let mut value = text();
        for part in parts.into_iter().rev() {
            // Any other type can have a `Show` of its own.
            ensure!(matches!(&part.ty, Ty::Word(_)) || part.ty == text().ty, "unsupported {} in a string", part.ty);
            if part.ty != Ty::Word(0) {
                value = Expr::bind(self.slot(), part, value);
            }
        }
        Ok(value)
    }

    fn embedded(&mut self, code: &'a str) -> Result<Expr> {
        let (ts, first) = tokens(code)?;
        let outer = (std::mem::replace(&mut self.ts, ts), std::mem::replace(&mut self.first, first), std::mem::replace(&mut self.pos, 0));
        let value = self.whole();
        let done = self.pos == self.ts.len();
        (self.ts, self.first, self.pos) = outer;
        ensure!(done || value.is_err(), "unsupported code in a string");
        value
    }

    fn member(&mut self, a: Expr, spot: &mut Option<Spot>) -> Result<Expr> {
        let method = self.take()?;
        if let (Ty::Seq(ty), "sort_by" | "retain", "{") = (&a.ty, method, self.peek()) {
            return self.arranged(method, ty.clone(), a, spot.take());
        }
        if let (Some(ty), "any" | "all", "{") = (a.ty.element().cloned(), method, self.peek()) {
            let slot = self.slot();
            self.steps.push(Step::Let(slot, a));
            self.closure(method, &ty, 1)?;
            return self.any(&format!("{method} of a sequence"), &BOOL);
        }
        if self.peek() != "(" || self.first[self.pos] {
            let part = a.field(method)?;
            if let (Some((_, path)), Kind::Field(_, i)) = (spot, &part.kind) {
                path.push(At::Part(*i));
            }
            return Ok(part);
        }
        let spot = spot.take();
        if matches!(&a.ty, Ty::Struct(_) | Ty::Enum(_)) && a.ty.signed().is_none() {
            // Blood reserves this name, so it is never a function of the package.
            if method == "clone" && self.eat("(") {
                self.need(")")?;
                return Ok(a);
            }
            let name = format!("{}.{method}", a.ty);
            let (name, text) = self.absolute(&name)?;
            let text = text.map_err(|why| anyhow::anyhow!("unsupported method {name}: {why}"))?;
            return self.call(&name, text, Some((a, spot)));
        }
        self.need("(")?;
        if let Some(ty) = a.ty.element() {
            if matches!((&a.ty, method), (Ty::Seq(_), "push" | "truncate" | "clear")) {
                return self.resized(method, ty.clone(), a, spot);
            }
            // `sort` compares by code of the library only for these.
            if matches!(&a.ty, Ty::Seq(_)) && (method == "reverse" || method == "sort" && matches!(**ty, Ty::Word(2..))) {
                self.need(")")?;
                let spot = spot.with_context(|| format!("unsupported receiver of {method}"))?;
                let len = self.slot();
                self.steps.push(Step::Let(len, a.clone().len()));
                let now = self.any(&format!("{method} of a Vec"), &a.ty)?.sized(Expr::var(len, Ty::Word(64)));
                self.change(&spot, now)?;
                return Ok(unit());
            }
            if matches!(&a.ty, Ty::Seq(_)) && method == "reserve" {
                self.arguments(&[Ty::Word(64)])?;
                return self.any("reserve of a Vec", &unit().ty);
            }
            if method == "get_view" || method == "get_cloned" && plain(ty, &|_, _| false) {
                let some = option((**ty).clone());
                let slot = self.slot();
                self.steps.push(Step::Let(slot, a.clone()));
                let whole = Expr::var(slot, a.ty.clone());
                let index = self.arguments(&[Ty::Word(64)])?.remove(0);
                let one = Expr { ty: Ty::Variant, kind: Kind::Open("Some".into(), vec![(None, whole.clone().at(index.clone())?)]) };
                let none = Expr { ty: Ty::Variant, kind: Kind::Open("None".into(), vec![]) };
                return Expr::choose(index.binary("<", whole.len())?, one.resolve(&some)?, none.resolve(&some)?);
            }
            if method == "contains" && ty.comparable() {
                let slot = self.slot();
                let want = (**ty).clone();
                self.steps.push(Step::Let(slot, a));
                self.arguments(&[want])?;
                return self.any("contains of a sequence", &BOOL);
            }
            self.need(")")?;
            return match method {
                "len" => Ok(a.len()),
                "is_empty" => a.len().binary("==", Expr::number(0)),
                "clone" | "view_of" => Ok(a),
                _ => bail!("unsupported method {method} of {}", a.ty),
            };
        }
        if let Some(w) = a.ty.signed() {
            return self.integer(method, a, w);
        }
        if matches!(a.ty, Ty::Map(_)) || a.ty == text().ty || a.ty == Ty::Opaque(BIG.into()) {
            return self.library(method, a, spot.is_some());
        }
        if let Ty::Opaque(name) = &a.ty
            && let Some(of) = name.strip_prefix(ATOMIC)
        {
            let of = Ty::Word(width(of.trim_end_matches('>')).context("an atomic word")?);
            return self.atomic(method, a, &of);
        }
        if let Ty::Opaque(name) = &a.ty
            && let Some(of) = name.strip_prefix(SIMD)
        {
            let (of, n) = of.trim_end_matches('>').split_once(", ").context("a SIMD vector")?;
            let (of, n) = (of.to_owned(), n.parse::<u64>()?);
            return self.vector(method, a, &of, n);
        }
        ensure!(matches!(a.ty, Ty::Word(_)), "unsupported method {method} of {}", a.ty);
        let w = a.word()?;
        let value = if let Some(to) = method.strip_prefix("to_").and_then(signed_width) {
            ensure!(w > 1, "cast must be from a word of known width");
            Expr { ty: signed(to), kind: Kind::Tuple(vec![a.cast(to)]) }
        } else if let Some(dest) = method.strip_prefix("to_") {
            let to = width(dest).with_context(|| format!("unsupported method {method}"))?;
            ensure!(w > 1 && to > 1, "cast must be between unsigned words of known width");
            a.cast(to)
        } else if matches!(method, "wrapping_add" | "wrapping_sub" | "wrapping_mul") {
            ensure!(w > 1, "{method} needs a word of known width");
            let mark = self.steps.len();
            let b = self.whole()?;
            let mut a = a;
            self.keep(mark, [&mut a])?;
            a.binary(method, b)?
        } else if let Some((add, _)) = saturated(&format!("std.u{w}.{method}")) {
            let ty = a.ty.clone();
            let mark = self.steps.len();
            let b = self.whole()?.resolve(&ty)?;
            let mut a = a;
            self.keep(mark, [&mut a])?;
            self.saturating(add, a, b)?
        } else if method == "cmp" {
            ensure!(w > 1, "cmp needs a word of known width");
            let ty = a.ty.clone();
            let (x, y) = (self.slot(), self.slot());
            let mark = self.steps.len();
            let b = self.whole()?.resolve(&ty)?;
            let mut a = a;
            self.keep(mark, [&mut a])?;
            let [p, q] = [x, y].map(|slot| Expr::var(slot, ty.clone()));
            let answer = |name: &str| Expr { ty: Ty::Variant, kind: Kind::Open(name.into(), vec![]) }.resolve(&ordering());
            let rest = Expr::choose(p.clone().binary("==", q.clone())?, answer("Equal")?, answer("Greater")?)?;
            let all = Expr::choose(p.binary("<", q)?, answer("Less")?, rest)?;
            Expr::bind(x, a, Expr::bind(y, b, all))
        } else if matches!(method, "trailing_zeros" | "leading_zeros") {
            ensure!(w > 1, "{method} needs a word of known width");
            let slot = self.slot();
            let x = Expr::var(slot, a.ty.clone());
            let lit = |n: u64| Expr { ty: a.ty.clone(), kind: Kind::Lit(n) };
            let mut all = lit(w.into());
            for i in (0..u64::from(w)).rev() {
                let bit = if method == "trailing_zeros" { i } else { u64::from(w) - 1 - i };
                all = Expr::choose(x.clone().binary("&", lit(1 << bit))?.binary("!=", lit(0))?, lit(i), all)?;
            }
            Expr::bind(slot, a, all)
        } else if method == "mul_wide" && w == 64 {
            let mark = self.steps.len();
            let b = self.whole()?.resolve(&a.ty)?;
            let mut a = a;
            self.keep(mark, [&mut a])?;
            wide::product(a, b)
        } else if method == "mul_hi" {
            ensure!(w > 1, "mul_hi needs a word of known width");
            let (ty, slot) = (a.ty.clone(), self.slot());
            self.steps.push(Step::Let(slot, a));
            self.arguments(std::slice::from_ref(&ty))?;
            return self.any("mul_hi", &ty);
        } else if method == "popcount" {
            ensure!(w > 1, "popcount needs a word of known width");
            self.ones(a, w)?
        } else {
            bail!("unsupported method {method}")
        };
        self.need(")")?;
        Ok(value)
    }

    /// A method that changes how many elements there are.
    fn resized(&mut self, method: &str, ty: Rc<Ty>, a: Expr, spot: Option<Spot>) -> Result<Expr> {
        let spot = spot.context("unsupported receiver that changes")?;
        let mut a = a;
        let mark = self.steps.len();
        let given = if method == "clear" {
            None
        } else {
            self.eat("move");
            let want = if method == "push" { (*ty).clone() } else { Ty::Word(64) };
            self.eat("move");
            let given = self.whole()?.resolve(&want)?;
            self.eat(",");
            Some(given)
        };
        self.need(")")?;
        self.keep(mark, [&mut a])?;
        // The argument can change the sequence too.
        let now = self.present(&spot)?;
        let value = match given {
            Some(x) if method == "push" => now.push(x)?,
            Some(n) => {
                let slot = self.slot();
                self.steps.push(Step::Let(slot, n));
                let n = Expr::var(slot, Ty::Word(64));
                let len = now.clone().len();
                now.sized(Expr::choose(n.clone().binary("<", len.clone())?, n, len)?)
            }
            None => now.sized(Expr::number(0).resolve(&Ty::Word(64))?),
        };
        self.change(&spot, value)?;
        Ok(unit())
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
                    let mark = self.steps.len();
                    let item = self.whole()?;
                    self.keep(mark, &mut items)?;
                    items.push(item);
                }
                self.need(")")?;
                ensure!(items.len() > 1, "unsupported tuple of one part");
                Expr::tuple(items)
            }
            "[" => {
                let mut items = vec![];
                while !self.eat("]") {
                    let mark = self.steps.len();
                    self.eat("move");
                    let item = self.whole()?;
                    self.keep(mark, &mut items)?;
                    items.push(item);
                    if items.len() == 1 && self.eat(";") {
                        let n = self.take()?.replace('_', "").parse().context("unsupported length of an array")?;
                        self.need("]")?;
                        let one = items.remove(0);
                        let ty = if one.ty.open() { Ty::List } else { Ty::Array(Rc::new(one.ty.clone()), n) };
                        let len = Expr::number(n).resolve(&Ty::Word(64))?;
                        return Ok(Expr { ty, kind: Kind::Fill(Box::new(len), Box::new(one)) });
                    }
                    if !self.eat(",") {
                        self.need("]")?;
                        break;
                    }
                }
                Expr::list(items)?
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
                let names = self.names.len();
                let a = self.expr(PREFIX)?;
                let found = self.names.split_off(names);
                self.denied = if self.fitted && t == "!" { found } else { vec![] };
                self.fitted = false;
                let w = a.word()?;
                ensure!(if t == "!" { w == 1 } else { w > 1 }, "unsupported unary operand");
                Expr { ty: a.ty.clone(), kind: Kind::Unary(t.into(), Box::new(a)) }
            }
            "if" => self.chosen()?,
            "match" => {
                self.pos -= 1;
                let ret = self.ret.take();
                let fence = std::mem::replace(&mut self.fence, self.names.len());
                let frames = std::mem::take(&mut self.frames);
                let value = self.matching(None, None)?;
                self.fence = fence;
                self.frames = frames;
                self.ret = ret;
                value
            }
            "true" | "false" => Expr::truth(t == "true"),
            "for" | "while" | "loop" | "fail" | "try" | "break" | "continue" | "defer" | "provide" | "unsafe" | "dbg" | "return" => {
                bail!("unsupported {t}")
            }
            "-" => {
                let minus = |e: Expr| Expr { ty: e.ty.clone(), kind: Kind::Unary("-".into(), Box::new(e)) };
                // `-128i8` is one number: there is no 128 of that type.
                if self.peek().starts_with(|c: char| c.is_ascii_digit()) && self.ahead(1) != "." {
                    let t = self.take()?;
                    let (digits, suffix) = t.split_once('i').map_or((t, None), |(s, w)| (s, Some(format!("i{w}"))));
                    let value = minus(numeral(digits)?);
                    ensure!(value.ty.open(), "unsupported negative number");
                    return match suffix {
                        Some(suffix) => value.resolve(&signed(signed_width(&suffix).context("unsupported numeral")?)),
                        None => Ok(value),
                    };
                }
                let a = self.expr(PREFIX)?;
                if a.ty == Ty::Word(0) {
                    return Ok(minus(a));
                }
                let zero = Expr::number(0).resolve(&a.ty)?;
                ensure!(a.ty.signed().is_some(), "unsupported unary operand");
                self.integers(zero, "-", a, self.wrap)?
            }
            _ if t.as_bytes()[0].is_ascii_digit() => numeral(t)?,
            _ if t.starts_with('\'') => character(t)?,
            _ if t.starts_with("b\"") => {
                let items = t[2..t.len() - 1].bytes().map(|b| Expr::number(b.into())).collect();
                Expr::list(items)?.resolve(&Ty::Seq(Rc::new(Ty::Word(8))))?
            }
            // Nothing reads a text string, so it has no parts.
            _ if t.starts_with('"') => self.string(t)?,
            _ if t.ends_with(['"', '#']) => text(),
            _ => match self.names.iter().rfind(|n| n.text == t) {
                Some(Name { alias: Some(spot), .. }) => self.present(spot)?,
                Some(n) => n.value.clone(),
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
            let mark = self.steps.len();
            let one = if end == ")" { (None, self.whole()?) } else { self.named()? };
            self.keep(mark, given.iter_mut().map(|(_, e)| e))?;
            given.push(one);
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
            let local = self.names.iter().rfind(|n| n.text == name).with_context(|| format!("unsupported field {name}"))?;
            if let Some(spot) = &local.alias { self.present(spot)? } else { local.value.clone() }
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
            let mark = self.steps.len();
            let one = self.named()?;
            self.keep(mark, given.iter_mut().map(|(_, e)| e))?;
            given.push(one);
            if !self.eat(",") {
                self.need("}")?;
                break;
            }
        }
        s.build(given)
    }

    /// A name of the package: its own namespace first, then a full path to a function.
    fn outside(&mut self) -> Result<Outside> {
        if !self.operations.is_empty() && self.ahead(1) == "." {
            let start = self.pos;
            let path = self.path()?;
            if let Some(operation) = self.operations.get(&path).cloned() {
                return Ok(Outside::Value(self.service_call(operation)?));
            }
            self.pos = start;
        }
        let t = self.ident()?;
        let (mut name, mut found) = self.reference(t)?;
        if let Err(why) = &found {
            let missing = format!("unsupported expression or nonlocal name {name}: {why}");
            ensure!(self.peek() == ".", "{missing}");
            if matches!(t, "Option" | "Ordering") {
                self.pos += 1;
                let variant = self.ident()?.to_owned();
                let given = self.given()?;
                return Ok(Outside::Value(Expr { ty: Ty::Variant, kind: Kind::Open(variant, given) }));
            }
            if t == "std"
                && self.ahead(2) == "."
                && let (Some(w), end @ ("MAX" | "MIN")) = (signed_width(self.ahead(1)), self.ahead(3))
            {
                self.pos += 4;
                let bits = 1 << (w - 1);
                let value = Expr { ty: Ty::Word(w), kind: Kind::Lit(if end == "MIN" { bits } else { bits - 1 }) };
                return Ok(Outside::Value(Expr { ty: signed(w), kind: Kind::Tuple(vec![value]) }));
            }
            if t == "std"
                && let ("u8" | "u16" | "u32" | "u64", ".", end @ ("MAX" | "MIN")) = (self.ahead(1), self.ahead(2), self.ahead(3))
            {
                let w = width(self.ahead(1)).context("a width")?;
                self.pos += 4;
                let value = if end == "MIN" { 0 } else { u64::MAX >> (64 - w) };
                return Ok(Outside::Value(Expr::number(value).resolve(&Ty::Word(w))?));
            }
            self.pos -= 1;
            let path = self.path()?;
            ensure!(self.peek() == "(", "unsupported expression {path}");
            (name, found) = self.reference(&path)?;
            if path == "Vec.filled" && matches!(&found, Err(why) if why == "Blood takes it for std.Vec.filled") {
                return Ok(Outside::Value(self.filled()?));
            }
            if path == "Box.new" && matches!(&found, Err(why) if why == "Blood takes it for std.Box.new") {
                self.need("(")?;
                self.eat("move");
                let one = self.whole()?;
                ensure!(!one.ty.open(), "unsupported value in a Box");
                self.eat(",");
                self.need(")")?;
                let slot = self.slot();
                self.steps.push(Step::Let(slot, one));
                return Ok(Outside::Value(Expr { ty: Ty::Opaque(BOXED.into()), kind: Kind::Tuple(vec![]) }));
            }
            if found.is_err() && (path.starts_with("std.bytes.load_") || path.starts_with("std.bigint.BigInt.")) {
                return Ok(Outside::Value(self.shelf(&path)?));
            }
            if found.is_err() && path.starts_with("std.simd.") {
                return Ok(Outside::Value(self.lane_call(&path)?));
            }
            if path == "std.sync.Atomic.new" && found.is_err() {
                self.need("(")?;
                self.eat("move");
                let one = self.whole()?;
                ensure!(matches!(one.ty, Ty::Word(1..)), "an atomic word needs a type");
                self.eat(",");
                self.need(")")?;
                let ty = Ty::Opaque(format!("{ATOMIC}{}>", one.ty));
                let slot = self.slot();
                self.steps.push(Step::Let(slot, one));
                return Ok(Outside::Value(Expr { ty, kind: Kind::Tuple(vec![]) }));
            }
            if found.is_err() && matches!(path.as_str(), "std.num.max" | "std.num.min") {
                return Ok(Outside::Value(self.extreme(path == "std.num.max")?));
            }
            if found.is_err() && path == "std.u64.mul_wide" {
                self.need("(")?;
                let mut given = self.arguments(&[Ty::Word(64), Ty::Word(64)])?;
                let (Some(b), Some(a)) = (given.pop(), given.pop()) else { bail!("expected two arguments") };
                return Ok(Outside::Value(wide::product(a, b)));
            }
            if found.is_err() && path == "std.u64.div_rem_wide" {
                return Ok(Outside::Value(self.divide_product()?));
            }
            if found.is_err()
                && let Some((add, w)) = saturated(&path)
            {
                self.need("(")?;
                let mut given = self.arguments(&[Ty::Word(w), Ty::Word(w)])?;
                let (Some(b), Some(a)) = (given.pop(), given.pop()) else { bail!("expected two arguments") };
                return Ok(Outside::Value(self.saturating(add, a, b)?));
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
        ensure!(self.shared.open.len() < 24, "definitions are nested too deeply");
        self.shared.open.push(name.clone());
        let mut r = Reader::open(self.shared, &name, text)?;
        let head = r.pos;
        if !r.eat("pub") {
            r.eat("priv");
        }
        ensure!(r.eat("const"), "{name} isn't a constant or a call");
        let short = r.path()?;
        ensure!(r.full(&short) == name, "unexpected binding for {name}");
        r.need(":")?;
        let ty = r.ty()?;
        ensure!(matches!(ty, Ty::Word(_)) || ty.signed().is_some(), "unsupported constant {name}: {ty}");
        r.need("=")?;
        let value = r.expr(1)?.resolve(&ty)?;
        ensure!(r.pos == r.ts.len(), "trailing tokens after {name}");
        // The bits decide, so a product or a quotient by a constant has a short proof.
        let bits = if let Kind::Tuple(mut parts) = value.kind { parts.remove(0) } else { value };
        let n = run(&bits, &mut vec![]).with_context(|| format!("{name} has no value"))?;
        let text = format!("{name}: {}", spelling(&r.ts[head..]));
        self.shared.used.insert(name, text);
        self.shared.open.pop();
        let bits = Expr { ty: bits.ty, kind: Kind::Lit(n) };
        Ok(Outside::Value(if ty.signed().is_some() { Expr { ty, kind: Kind::Tuple(vec![bits]) } } else { bits }))
    }

    /// Any value of this type, for the result of something in the library.
    fn any(&mut self, name: &str, ty: &Ty) -> Result<Expr> {
        if self.check.is_none() {
            bail!(Around(self.shared.open.last().cloned().unwrap_or_default()));
        }
        let note = format!(
            "{name}: Box takes any result of its type. When it traps, and that it returns otherwise, comes from the library of the Blood that this report names"
        );
        self.shared.loops.insert((name.to_owned(), usize::MAX), (note, BTreeMap::new()));
        let slot = self.fresh(format!("the result of {name}"), ty);
        Ok(Expr::var(slot, ty.clone()))
    }

    /// The rest of a call with these parameters. The arguments run, with their traps.
    fn arguments(&mut self, types: &[Ty]) -> Result<Vec<Expr>> {
        let (mark, mut given, mut said) = (self.steps.len(), vec![], vec![]);
        for ty in types {
            self.eat("move");
            let (before, from) = (self.steps.len(), self.pos);
            let one = self.whole()?;
            said.push(self.say(from, self.pos).map(wrap));
            let one = self.fit(one, ty)?;
            self.keep(before, &mut given)?;
            given.push(one);
            if !self.eat(",") {
                break;
            }
        }
        self.need(")")?;
        ensure!(given.len() == types.len(), "expected {} arguments", types.len());
        let mut places = vec![];
        for one in given {
            let (slot, ty) = (self.slot(), one.ty.clone());
            self.steps.push(Step::Let(slot, one));
            places.push(Expr::var(slot, ty));
        }
        ensure!(self.steps.len() >= mark, "lost an argument");
        self.said = said;
        Ok(places)
    }

    /// A value as this type. Blood takes a `str` as its bytes.
    fn fit(&mut self, one: Expr, ty: &Ty) -> Result<Expr> {
        if one.ty == text().ty && *ty == Ty::Seq(Rc::new(Ty::Word(8))) {
            let slot = self.slot();
            self.steps.push(Step::Let(slot, one));
            return self.any("the bytes of a str", ty);
        }
        one.resolve(ty)
    }

    /// `v[from..to]`, after `from`. Of its elements nothing is known.
    fn slice(&mut self, v: Expr, from: Expr, (begin, bracket): (usize, usize)) -> Result<Expr> {
        let ty = v.ty.clone();
        let dots = self.pos;
        self.need(".")?;
        self.need(".")?;
        ensure!(self.peek() != "=", "unsupported closed slice");
        let (v, len) = {
            let slot = self.slot();
            self.steps.push(Step::Let(slot, v));
            (Expr::var(slot, ty.clone()), self.slot())
        };
        let start = self.slot();
        self.steps.push(Step::Let(start, from.resolve(&Ty::Word(64))?));
        self.steps.push(Step::Let(len, v.len()));
        let word = |slot| Expr::var(slot, Ty::Word(64));
        let to = if self.peek() == "]" { word(len) } else { self.whole()?.resolve(&Ty::Word(64))? };
        self.need("]")?;
        let end = self.slot();
        self.steps.push(Step::Let(end, to));
        if let Some(v) = self.say(begin, bracket) {
            let first = self.say(bracket + 1, dots).filter(|s| !s.is_empty()).map(wrap);
            let last = self.say(dots + 2, self.pos - 1).filter(|s| !s.is_empty()).map(wrap);
            if let (Some(a), Some(b)) = (&first, &last) {
                self.want(format!("{a} <= {b}"));
            }
            if let Some(s) = last.or(first) {
                self.want(format!("{s} <= {}", length(&v)));
            }
        }
        self.steps.push(Step::Assert(word(start).binary("<=", word(end))?.binary("&&", word(end).binary("<=", word(len))?)?));
        let ty = Ty::Seq(ty.element().context("a sequence")?.clone());
        Ok(self.any("a slice of a sequence", &ty)?.sized(word(end).binary("wrapping_sub", word(start))?))
    }

    /// A method of a `Map`, a `str` or a `BigInt`. The place and the arguments were read, so only the result is open.
    fn library(&mut self, method: &str, a: Expr, changes: bool) -> Result<Expr> {
        let number = Ty::Word(64);
        let name = format!("{method} of {}", a.ty);
        let (types, result) = match (&a.ty, method) {
            (Ty::Map(of), _) => {
                let (key, value) = (&of.0, &of.1);
                ensure!(plain(key, &|eq, hash| eq && hash), "unsupported method {name}");
                match method {
                    "lookup" => (vec![key.clone()], option(value.clone())),
                    "contains" => (vec![key.clone()], BOOL),
                    "len" => (vec![], number),
                    "is_empty" => (vec![], BOOL),
                    "remove" if changes => (vec![key.clone()], option(value.clone())),
                    // Box knows nothing of what a map holds, so nothing changes for it.
                    "insert" if changes => (vec![key.clone(), value.clone()], unit().ty),
                    "clear" if changes => (vec![], unit().ty),
                    _ => bail!("unsupported method {name}"),
                }
            }
            (_, "clone" | "view_of") => {
                self.need(")")?;
                return Ok(a);
            }
            (Ty::Opaque(of), "len") if of == "str" => (vec![], number),
            (Ty::Opaque(of), "bit_len") if of == BIG => (vec![], number),
            (Ty::Opaque(of), "is_zero") if of == BIG => (vec![], BOOL),
            (Ty::Opaque(of), "to_u64_wrapping") if of == BIG => (vec![], number),
            (Ty::Opaque(of), "is_empty") if of == "str" => (vec![], BOOL),
            _ => bail!("unsupported method {name}"),
        };
        if !a.place() {
            let slot = self.slot();
            self.steps.push(Step::Let(slot, a));
        }
        self.arguments(&types)?;
        self.any(&name, &result)
    }

    /// Other threads can change an atomic word at any time. So a read gives any value, and a write tells Box nothing.
    fn atomic(&mut self, method: &str, a: Expr, of: &Ty) -> Result<Expr> {
        let given = match method {
            "load" => false,
            "store" | "fetch_add" | "fetch_sub" | "fetch_and" | "fetch_or" => true,
            _ => bail!("unsupported method {method} of {}", a.ty),
        };
        let slot = self.slot();
        self.steps.push(Step::Let(slot, a));
        if given {
            let x = self.whole()?.resolve(of)?;
            let slot = self.slot();
            self.steps.push(Step::Let(slot, x));
            self.need(",")?;
        }
        self.need(".")?;
        ensure!(matches!(self.take()?, "Relaxed" | "Acquire" | "Release" | "AcqRel" | "SeqCst"), "unsupported order of an atomic access");
        self.eat(",");
        self.need(")")?;
        if method == "store" { Ok(unit()) } else { self.any(&format!("{method} of an atomic word"), of) }
    }

    /// A method of a SIMD vector.
    fn vector(&mut self, method: &str, a: Expr, of: &str, n: u64) -> Result<Expr> {
        let slot = self.slot();
        self.steps.push(Step::Let(slot, a));
        if method == "bitmask" && of == "bool" {
            self.need(")")?;
            return self.any("bitmask of a SIMD vector", &Ty::Word(32));
        }
        ensure!(method == "store_slice" && of != "bool", "unsupported method {method} of simd<{of}, {n}>");
        self.need("mut")?;
        let begin = self.pos;
        let (whole, spot) = self.target()?;
        let ty = whole.ty.clone();
        ensure!(ty.element().is_some_and(|t| t.to_string() == of), "unexpected target of store_slice");
        // The whole place, or a part of it.
        let part = if self.peek() == "[" && !self.first[self.pos] {
            let bracket = self.pos;
            self.pos += 1;
            let from = if self.peek() == "." { Expr::number(0) } else { self.whole()? };
            self.slice(whole.clone(), from, (begin, bracket))?
        } else {
            whole.clone()
        };
        let said = self.say(begin, self.pos);
        let len = self.slot();
        self.steps.push(Step::Let(len, part.len()));
        self.need(",")?;
        let from = self.pos;
        let at = self.whole()?.resolve(&Ty::Word(64))?;
        let index = self.say(from, self.pos);
        self.eat(",");
        self.need(")")?;
        self.lanes_fit((said, index), Expr::var(len, Ty::Word(64)), at, n)?;
        // Of the elements nothing is known now. How many there are stays.
        let count = self.slot();
        self.steps.push(Step::Let(count, whole.len()));
        let now = self.any("store_slice of a SIMD vector", &ty)?;
        let now = if matches!(ty, Ty::Seq(_)) { now.sized(Expr::var(count, Ty::Word(64))) } else { now };
        self.change(&spot, now)?;
        Ok(unit())
    }

    /// `n` elements from `at` have to be inside.
    fn lanes_fit(&mut self, said: (Option<String>, Option<String>), len: Expr, at: Expr, n: u64) -> Result<()> {
        if let (Some(v), Some(at)) = said {
            let v = length(&v);
            self.want(format!("{v} >= {n}"));
            self.want(format!("{at} <= {v} - {n}"));
        }
        let slot = self.slot();
        self.steps.push(Step::Let(slot, at));
        let at = Expr::var(slot, Ty::Word(64));
        let room = len.clone().binary("wrapping_sub", at.clone())?.binary(">=", Expr::number(n))?;
        self.steps.push(Step::Assert(at.binary("<=", len)?.binary("&&", room)?));
        Ok(())
    }

    /// A function of `std.simd`, such as `std.simd.u32x8.load_slice`.
    fn lane_call(&mut self, path: &str) -> Result<Expr> {
        let missing = || format!("unsupported call of {path}");
        let (name, method) = path.trim_start_matches("std.simd.").split_once('.').with_context(missing)?;
        let (of, n) = lanes(name).with_context(missing)?;
        let one = width(of).map(Ty::Word).or(signed_width(of).map(signed)).with_context(missing)?;
        let (ty, array) = (simd(of, n), Ty::Array(Rc::new(one.clone()), n));
        self.need("(")?;
        let (types, result) = match method {
            "load_slice" => {
                let given = self.arguments(&[Ty::Seq(Rc::new(one)), Ty::Word(64)])?;
                let said = self.said.clone();
                if let [v, at] = &said[..] {
                    self.lanes_fit((v.clone(), at.clone()), given[0].clone().len(), given[1].clone(), n)?;
                } else {
                    bail!(missing());
                }
                return self.any(path, &ty);
            }
            "splat" => (vec![one], ty),
            "from_array" => (vec![array], ty),
            "to_array" => (vec![ty], array),
            "max" | "min" | "wrapping_add" | "wrapping_sub" => (vec![ty.clone(), ty.clone()], ty),
            "swizzle" if name == "u8x32" || name == "u8x16" => (vec![ty.clone(), ty.clone()], ty),
            "madd" if name == "i16x16" || name == "i16x8" => (vec![ty.clone(), ty], simd("i32", n / 2)),
            "widen_u8" if name == "i16x16" => (vec![simd("u8", n)], ty),
            _ => bail!(missing()),
        };
        self.arguments(&types)?;
        self.any(path, &result)
    }

    /// A function of the library whose result Box leaves open.
    fn shelf(&mut self, path: &str) -> Result<Expr> {
        self.need("(")?;
        let big = Ty::Opaque(BIG.into());
        let width = match path {
            "std.bytes.load_u32_le" => 32,
            "std.bytes.load_u64_le" => 64,
            _ => {
                let types = match path {
                    "std.bigint.BigInt.zero" | "std.bigint.BigInt.one" => vec![],
                    "std.bigint.BigInt.from_u64" => vec![Ty::Word(64)],
                    _ => bail!("unsupported call of {path}"),
                };
                self.arguments(&types)?;
                return self.any(path, &big);
            }
        };
        let given = self.arguments(&[Ty::Seq(Rc::new(Ty::Word(8))), Ty::Word(64)])?;
        let (len, at) = (given[0].clone().len(), given[1].clone());
        let size = Expr::number(u64::from(width) / 8);
        if let [Some(v), Some(at)] = &self.said.clone()[..] {
            let bytes = width / 8;
            let v = length(v);
            self.want(format!("{v} >= {bytes}"));
            self.want(format!("{at} <= {v} - {bytes}"));
        }
        let fits = at.clone().binary("<=", len.clone())?.binary("&&", len.binary("wrapping_sub", at)?.binary(">=", size)?)?;
        self.steps.push(Step::Assert(fits));
        self.any(path, &Ty::Word(width))
    }

    /// The block of a method, such as `{ x => x > 0 }`. It can run for any elements, or for none.
    fn closure(&mut self, method: &str, ty: &Ty, arity: usize) -> Result<()> {
        let end = self.close(self.pos)?;
        self.need("{")?;
        let count = self.names.len();
        for i in 0..arity {
            ensure!(i == 0 || self.eat(","), "unsupported closure");
            let name = self.ident()?;
            let one = self.any(&format!("{method} of a sequence"), ty)?;
            let slot = self.bind(name, ty.clone())?;
            self.steps.push(Step::Let(slot, one));
        }
        self.need("=>")?;
        let ret = self.ret.take();
        let fence = std::mem::replace(&mut self.fence, self.names.len());
        let value = self.whole()?;
        (self.ret, self.fence) = (ret, fence);
        ensure!(self.pos == end, "unsupported closure");
        self.pos += 1;
        ensure!(method == "sort_by" || value.ty == BOOL, "expected a condition");
        self.names.truncate(count);
        let slot = self.slot();
        self.steps.push(Step::Let(slot, value));
        Ok(())
    }

    /// `v.sort_by { a, b => .. }` and `v.retain { a => .. }`. The closure can run for any elements.
    fn arranged(&mut self, method: &str, ty: Rc<Ty>, a: Expr, spot: Option<Spot>) -> Result<Expr> {
        let spot = spot.with_context(|| format!("unsupported receiver of {method}"))?;
        self.closure(method, &ty, if method == "sort_by" { 2 } else { 1 })?;
        let all = self.any(&format!("{method} of a Vec"), &a.ty)?;
        let n = self.slot();
        let len = Expr::var(n, Ty::Word(64));
        self.steps.push(Step::Let(n, a.len()));
        let len = if method == "sort_by" {
            len
        } else {
            let fewer = all.clone().len();
            Expr::choose(fewer.clone().binary("<", len.clone())?, fewer, len)?
        };
        let all = all.sized(len);
        self.change(&spot, all)?;
        Ok(unit())
    }

    /// The larger or the smaller of two words, by the documented rule of Blood 0.0.25.
    fn extreme(&mut self, larger: bool) -> Result<Expr> {
        let slots = [self.slot(), self.slot()];
        self.need("(")?;
        let mut given = vec![];
        while !self.eat(")") {
            self.eat("move");
            let mark = self.steps.len();
            let one = self.whole()?;
            self.keep(mark, &mut given)?;
            given.push(one);
            if !self.eat(",") {
                self.need(")")?;
                break;
            }
        }
        let (Some(b), Some(a), true) = (given.pop(), given.pop(), given.is_empty()) else { bail!("expected two arguments") };
        let ty = if a.ty.signed().is_some() {
            a.ty.clone()
        } else if b.ty.signed().is_some() {
            b.ty.clone()
        } else {
            Ty::Word(a.word()?.max(b.word()?))
        };
        ensure!(ty != BOOL, "unsupported comparison of bool");
        let (a, b) = (a.resolve(&ty)?, b.resolve(&ty)?);
        let [x, y] = slots.map(|slot| Expr::var(slot, ty.clone()));
        let c = self.compared(y.clone(), if larger { ">" } else { "<" }, x.clone())?;
        Ok(Expr::bind(slots[0], a, Expr::bind(slots[1], b, Expr::choose(c, y, x)?)))
    }

    /// `Vec.filled(n, x)`.
    fn filled(&mut self) -> Result<Expr> {
        self.need("(")?;
        let mut n = self.whole()?.resolve(&Ty::Word(64))?;
        self.need(",")?;
        self.eat("move");
        let mark = self.steps.len();
        let x = self.whole()?;
        self.keep(mark, [&mut n])?;
        self.eat(",");
        self.need(")")?;
        self.shared.filled = true;
        let ty = if x.ty.open() { Ty::List } else { Ty::Seq(Rc::new(x.ty.clone())) };
        Ok(Expr { ty, kind: Kind::Fill(Box::new(n), Box::new(x)) })
    }

    /// Put a function in the place of its call. A receiver is the first argument.
    fn call(&mut self, name: &str, text: &'a str, receiver: Option<(Expr, Option<Spot>)>) -> Result<Expr> {
        self.called(name, text, receiver).map_err(|e| {
            let retry = e.is::<Needs>() || e.is::<Changed>() || e.is::<Around>() || e.is::<Again>() || e.is::<Wider>();
            if retry || e.is::<Within>() { e } else { anyhow::Error::new(Within(format!("{e:#}, in {name}"))) }
        })
    }

    fn called(&mut self, name: &str, text: &'a str, receiver: Option<(Expr, Option<Spot>)>) -> Result<Expr> {
        let inner = self.shared.open.iter().position(|n| n == name);
        if inner.is_some_and(|i| i > 0) && !self.shared.again.contains(name) {
            bail!(Again(name.to_owned()));
        }
        ensure!(self.shared.open.len() < 24, "calls are nested too deeply");
        self.shared.promise = inner.is_some();
        self.shared.every = self.asks && inner.is_none();
        if inner == Some(0) && writes(name).is_none() {
            // Then its returns have to show what the inner calls take from it.
            WRITES.with_borrow_mut(|w| w.insert(name.to_owned(), vec![]));
            bail!(Wider(name.to_owned()));
        }
        // A clause has to know the value, so a call in one is read whole.
        if self.shared.apart && inner.is_none() && self.check.is_some() {
            self.shared.around.insert(name.to_owned());
            self.shared.again.insert(name.to_owned());
        }
        let mut said = vec![];
        let first = self.receiver.take();
        let mark = self.shared.wants.len();
        self.shared.open.push(name.to_owned());
        let depth = self.shared.open.len();
        let read = definition(self.shared, name, text)?;
        let inside = self.shared.wants.split_off(mark);
        // The arguments still belong to the caller.
        self.shared.open.pop();
        self.need("(")?;
        let (mut given, mut changed) = (vec![], vec![]);
        let mut receiver = receiver;
        for (i, (_, ty)) in read.params.iter().enumerate() {
            let mutable = read.way.muts.contains(&i);
            if let Some((value, spot)) = receiver.take() {
                said.push(first.clone());
                given.push(value.resolve(ty)?);
                if mutable {
                    changed.push(spot.context("unsupported receiver that changes")?);
                }
            } else {
                if !given.is_empty() && self.ts[self.pos - 1] != "(" {
                    self.need(",")?;
                }
                if mutable {
                    self.need("mut")?;
                    let from = self.pos;
                    let (value, spot) = self.target()?;
                    said.push(self.say(from, self.pos));
                    given.push(value.resolve(ty)?);
                    changed.push(spot);
                    continue;
                }
                self.eat("move");
                let (mark, from) = (self.steps.len(), self.pos);
                let one = self.whole()?;
                said.push(self.say(from, self.pos));
                let one = self.fit(one, ty)?;
                self.keep(mark, &mut given)?;
                given.push(one);
            }
        }
        self.eat(",");
        self.need(")")?;
        // What the called function asks of its parameters, it asks of these arguments.
        for want in inside {
            let put = |words: &str| {
                let mut words = words.to_owned();
                for (i, given) in said.iter().enumerate() {
                    if let Some(given) = given {
                        words = words.replace(&format!("\u{1}{depth}.{i}\u{2}"), &wrap(given.clone()));
                    }
                }
                (!words.contains(&format!("\u{1}{depth}."))).then_some(words)
            };
            let Some(text) = put(&want.text) else { continue };
            // Without a test that the caller can't say, the condition is only stronger.
            let inner = want.tests.iter().filter_map(|(test, yes)| Some((put(test)?, *yes)));
            let tests = self.tests.iter().cloned().chain(inner).collect();
            self.shared.wants.push(Want { tests, text });
        }
        self.shared.obliged |= read.pre.is_some() || read.post.is_some();
        if read.pre.as_ref().is_some_and(Expr::every) && inner.is_none() && !self.shared.again.contains(name) {
            // Its code can use the condition only for arguments of its own.
            bail!(Again(name.to_owned()));
        }
        if read.looped {
            return self.around(name, read, given, &changed, inner.is_some());
        }
        let mut value = read.body;
        if let Some(post) = read.post {
            value = Expr::bind(read.out, value, Expr::assert(post, Expr::var(read.out, read.way.full.clone())));
        }
        if let Some(pre) = read.pre {
            value = Expr::assert(pre, value);
        }
        let value = given.into_iter().zip(read.slots).rev().fold(value, |body, (init, slot)| Expr::bind(slot, init, body));
        if changed.is_empty() {
            return Ok(value);
        }
        let slot = self.slot();
        let all = Expr::var(slot, value.ty.clone());
        self.steps.push(Step::Let(slot, value));
        for (i, spot) in changed.iter().enumerate() {
            self.replace(spot, all.clone().part(i + 1)?, &of_one(&read.wrote, read.way.muts[i]))?;
        }
        all.part(0)
    }

    /// Call a function with a loop. What it needs is asked for these arguments. Of its result only the clause is known.
    fn around(&mut self, name: &str, read: Read, given: Vec<Expr>, changed: &[Spot], inner: bool) -> Result<Expr> {
        if self.check.is_none() {
            bail!(Around(self.shared.open.last().cloned().unwrap_or_default()));
        }
        // On a path that doesn't reach the call, its clause may be false. Without a clause Box takes nothing for granted.
        ensure!(self.ret.is_some() || read.post.is_none(), "unsupported call of a function with a loop inside an expression");
        let mut body = (!inner).then_some(read.body);
        if self.shared.again.contains(name) {
            // Its inner calls rest on its contract, so that has to hold for any arguments.
            if let Some(mut all) = body.take() {
                if let Some(pre) = &read.pre {
                    all = Expr::choose(pre.clone(), all, Expr::truth(true))?;
                }
                for (slot, (text, ty)) in read.slots.iter().zip(&read.params).rev() {
                    let open = self.fresh(format!("any {text} of {}", read.short), ty);
                    all = Expr::bind(*slot, Expr::var(open, ty.clone()), all);
                }
                self.steps.push(Step::Assert(all));
            }
        }
        if inner {
            let note = format!(
                "{name} calls itself, directly or not: Box takes the inner call by its contract. That this is sound at every depth is a rule of Box. It doesn't claim that the calls end or fit the stack"
            );
            self.shared.loops.insert((name.to_owned(), usize::MAX), (note, BTreeMap::new()));
        }
        if self.shared.apart && !inner {
            let note = format!("{name}: Box takes the call by its contract, and checks the code of {name} here for any arguments that the contract admits");
            self.shared.loops.entry((name.to_owned(), usize::MAX)).or_insert((note, BTreeMap::new()));
        }
        for (slot, value) in read.slots.iter().zip(given) {
            self.steps.push(Step::Let(*slot, value));
        }
        let pre = read.pre.map(|pre| self.asked(name, pre)).transpose()?;
        self.steps.extend(pre.into_iter().chain(body).map(Step::Assert));
        let open = self.fresh(format!("the result of {}", read.short), &read.way.full);
        let all = Expr::var(read.out, read.way.full.clone());
        let result = Expr::var(open, read.way.full.clone());
        let mut value = result.clone();
        let mut closed = false;
        for (k, &i) in read.way.muts.iter().enumerate() {
            let parts = of_one(&read.wrote, i);
            closed |= !parts.iter().any(Vec::is_empty);
            let new = result.clone().part(k + 1)?;
            let mut last = Expr::var(read.slots[i], new.ty.clone());
            for part in &parts {
                let way = part.iter().map(|&i| At::Part(i)).collect::<Vec<_>>();
                last = last.with(&way, through(&new, part)?)?;
                last = self.named_value(last);
            }
            value = value.with(&[At::Part(k + 1)], last)?;
            value = self.named_value(value);
        }
        if closed {
            let parts = read.wrote.iter().map(|(i, part)| {
                let (text, ty) = &read.params[*i];
                let names =
                    part.iter().fold((format!("`{text}"), ty.clone()), |(text, ty), &i| (format!("{text}.{}", part_name_of(&ty, i)), ty.parts()[i].clone()));
                names.0 + "`"
            });
            let parts = parts.collect::<Vec<_>>();
            let parts = if parts.is_empty() { "nothing".into() } else { parts.join(", ") };
            let note = format!("{name}: of its `mut` parameters it writes only {parts}. Box compares the rest at each return, and keeps it at each call");
            self.shared.loops.insert((name.to_owned(), usize::MAX - 1), (note, BTreeMap::new()));
        }
        self.steps.push(Step::Let(read.out, value));
        if let Some(post) = read.post {
            let not = Expr { ty: BOOL, kind: Kind::Unary("!".into(), Box::new(post)) };
            self.steps.push(Step::Leave(not, Expr::truth(true)));
        }
        if changed.is_empty() {
            return Ok(all);
        }
        for (i, spot) in changed.iter().enumerate() {
            self.replace(spot, all.clone().part(i + 1)?, &of_one(&read.wrote, read.way.muts[i]))?;
        }
        all.part(0)
    }

    /// `value is pattern`. Its names hold in the rest of the condition and in the first arm.
    fn is(&mut self, a: Expr, told: Option<String>) -> Result<Expr> {
        if a.place() {
            return Ok(self.about(told, &a)?.unwrap_or(Expr::truth(true)));
        }
        let names = self.names.len();
        let slot = self.slot();
        let place = Expr::var(slot, a.ty.clone());
        ensure!(!a.ty.open(), "a pattern needs a value of known type");
        let test = self.about(told, &place)?.unwrap_or(Expr::truth(true));
        // Nothing here has an effect, so a name can stand for a part of the value read again.
        for n in &mut self.names[names..] {
            n.value = n.value.clone().within(slot, &a);
        }
        Ok(Expr::bind(slot, a, test))
    }

    /// Names for the parts of a value, and what has to hold for the pattern to fit. Nothing if it always fits.
    fn pattern(&mut self, place: &Expr) -> Result<Option<Expr>> {
        let from = self.names.len();
        let mut test = self.single(place)?;
        while self.eat("|") {
            // The first pattern that fits gives the names their values.
            let older = self.names.split_off(from);
            let more = self.single(place)?;
            let newer = self.names.split_off(from);
            ensure!(older.len() == newer.len(), "the alternatives of a pattern differ in their names");
            self.either |= !older.is_empty();
            for n in older {
                let other = newer.iter().find(|m| m.text == n.text).context("the alternatives of a pattern differ in their names")?;
                ensure!(n.value.ty == other.value.ty, "the types of {} differ", n.text);
                let value = if let Some(test) = &test { Expr::choose(test.clone(), n.value, other.value.clone())? } else { n.value };
                self.names.push(Name { text: n.text, value, says: n.says, alias: n.alias });
            }
            test = match (test, more) {
                (Some(a), Some(b)) => Some(a.binary("||", b)?),
                _ => None,
            };
        }
        Ok(test)
    }

    /// The names of this pattern, for a value that the condition of a contract can give this way.
    fn about(&mut self, told: Option<String>, place: &Expr) -> Result<Option<Expr>> {
        let old = (std::mem::replace(&mut self.told, told), std::mem::replace(&mut self.inside, false));
        let test = self.pattern(place);
        (self.told, self.inside) = old;
        test
    }

    /// The text of a value with the pattern that it fits.
    fn fitting(&self, told: Option<&String>, start: usize, end: usize) -> Option<String> {
        let pattern = self.say(start, end)?;
        let text = format!("{} is {pattern}", told?);
        Some(if pattern.contains(" | ") { format!("({text})") } else { text })
    }

    /// A name of a pattern.
    fn part_name(&mut self, text: &'a str, value: Expr) -> Result<()> {
        let says = if !self.inside {
            self.told.clone()
        } else if self.told.is_some() && !self.names.iter().any(|n| n.text == text) {
            Some(text.to_owned())
        } else {
            None
        };
        self.name(text, value)?;
        self.names.last_mut().context("a name")?.says = says;
        Ok(())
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
                    let outer = std::mem::replace(&mut self.inside, true);
                    let fields = match self.peek() {
                        "(" => self.parts(&inside)?,
                        // The brace after a condition opens its block.
                        "{" if self.braced() => self.members(&inside, &e.variants[index].1)?,
                        _ => None,
                    };
                    self.inside = outer;
                    both(Some(test), fields)?
                }
                Ty::Struct(s) if self.peek() == "{" => self.members(place, &s.fields)?,
                Ty::Word(_) if t == path && !t.bytes().any(|b| b.is_ascii_lowercase()) && !self.names.iter().any(|n| n.text == t) => {
                    // Blood compares with a constant here. A name in lower case is always new, even if a constant has it.
                    self.pos -= 1;
                    let Outside::Value(value) = self.outside()? else { bail!("unsupported pattern {path}") };
                    ensure!(matches!(value.kind, Kind::Lit(_)) && value.ty == place.ty, "unsupported pattern {path} for {}", place.ty);
                    Some(place.clone().binary("==", value)?)
                }
                _ => {
                    ensure!(t == path && t.starts_with(|c: char| c.is_ascii_lowercase()), "unsupported pattern {path} for {}", place.ty);
                    self.part_name(t, place.clone())?;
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
        let told = self.told.clone();
        for i in 0..count {
            if i > 0 {
                self.need(",")?;
            }
            let part = place.clone().part(i)?;
            self.told = told.as_ref().map(|s| format!("{s}.{i}"));
            test = both(test, self.pattern(&part)?)?;
        }
        self.told = told;
        self.eat(",");
        self.need(")")?;
        Ok(test)
    }

    fn members(&mut self, place: &Expr, fields: &[Field]) -> Result<Option<Expr>> {
        self.need("{")?;
        let mut test = None;
        let told = self.told.clone();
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
                self.told = told.as_ref().map(|s| format!("{s}.{name}"));
                test = both(test, self.pattern(&part)?)?;
            } else {
                // Blood 0.0.25 compares with a constant or variant of this name, and 0.0.26 binds a new name (#7118).
                ensure!(name.starts_with(|c: char| c.is_ascii_lowercase()), "unsupported {name} alone in a pattern: write {name}: and what it stands for");
                self.told = told.as_ref().map(|s| format!("{s}.{name}"));
                self.part_name(name, part)?;
            }
            if !self.eat(",") {
                self.need("}")?;
                break;
            }
        }
        self.told = told;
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
        let names = self.names.clone();
        let frames = std::mem::take(&mut self.frames);
        let value = self.arm(None, names.len())?;
        self.frames = frames;
        self.names = names;
        self.pos = end + 1;
        Ok(value)
    }

    /// Read a block, and go on where it says. Names after the first `names` end with it.
    fn arm(&mut self, resume: Option<usize>, names: usize) -> Result<Expr> {
        self.need("{")?;
        let sink = if resume.is_none() { self.frames.last().and_then(|f| f.sink.clone()) } else { None };
        self.frames.push(Frame { names, resume, turn: None, sink, defers: vec![] });
        self.run()
    }

    fn returned(&mut self) -> Result<Expr> {
        let word = self.take()?;
        let way = self.ret.clone().with_context(|| format!("unsupported {word} inside an expression"))?;
        if word == "fail" {
            let error = self.whole()?;
            return self.failure(&way, error);
        }
        ensure!(word == "return", "expected return, found {word}");
        let empty = way.ret == unit().ty && matches!(self.peek(), "}" | ";" | ",");
        let value = if empty { unit() } else { self.whole()? };
        self.finish(&way, value)
    }

    /// Everything from here to the end of the region, as one expression.
    fn run(&mut self) -> Result<Expr> {
        self.deeper()?;
        let mark = self.steps.len();
        let value = match self.peek() {
            "}" => {
                let frame = self.frames.pop().context("unexpected end of a block")?;
                if let Some(turn) = frame.turn {
                    let value = self.turned(&turn)?;
                    self.shared.depth -= 1;
                    return self.flush(mark, value);
                }
                if let Some(resume) = frame.resume {
                    self.pos = resume;
                    self.names.truncate(frame.names);
                    self.run()?
                } else {
                    self.ending(unit()).context("a block without a value")?
                }
            }
            // After a block that is a statement, as in `if b { return }; x`.
            ";" if self.pos > 0 && self.ts[self.pos - 1] == "}" => {
                self.pos += 1;
                self.run()?
            }
            "let" => self.local()?,
            "defer" => {
                ensure!(self.frames.len() == 1 && self.ret.is_some(), "unsupported defer in an inner block");
                self.pos += 1;
                ensure!(self.peek() == "{", "unsupported defer without a block");
                let one = (self.pos, self.names.len());
                self.pos = self.close(self.pos)? + 1;
                self.eat(";");
                self.frames[0].defers.push(one);
                self.run()?
            }
            "while" | "for" | "loop" => self.looping()?,
            "break" | "continue" => self.jump()?.0,
            "return" | "fail" => {
                let value = self.returned()?;
                self.eat(";");
                ensure!(self.peek() == "}", "code after the end");
                value
            }
            "if" => {
                let after = self.after_if()?;
                self.branch(self.goes_on(after), None)?
            }
            "match" => {
                let after = self.after(self.pos + 1)?;
                self.matching(self.goes_on(after), None)?
            }
            name if self.assigns() => {
                ensure!(self.names.iter().any(|n| n.text == name), "unsupported assignment to {name}");
                let begin = self.pos;
                let (old, mut spot) = self.target()?;
                let at = self.pos;
                let op = self.take()?;
                let before = self.steps.len();
                self.eat("move");
                let simple = if op == "=" { self.simple()? } else { Some(self.whole()?) };
                let Some(mut value) = simple else {
                    let plain = |at: &At| matches!(at, At::Part(_) | At::Item(Expr { kind: Kind::Lit(_) | Kind::Var(_), .. }));
                    ensure!(spot.1.iter().all(plain), "unsupported index before a value with several paths");
                    let value = self.through(Some(old.ty).filter(|ty| !ty.open()), Into::Place(spot))?;
                    self.shared.depth -= 1;
                    return self.flush(mark, value);
                };
                // The indexes come first. Whether they are inside is only asked at the end.
                self.keep(before, spot.1.iter_mut().filter_map(|at| if let At::Item(i) = at { Some(i) } else { None }))?;
                if op != "=" {
                    ensure!(self.steps.len() == before, "unsupported effect in {op}");
                    let op = &op[..op.len() - 1];
                    value = if self.wrap { self.wrapped(old, op, value)? } else { self.compared(old, op, value)? };
                    self.fits_word(op, &value.ty, (begin, at), (at + 1, self.pos));
                }
                self.change(&spot, value)?;
                self.eat(";");
                self.run()?
            }
            _ => {
                let value = self.whole()?;
                if self.peek() == "}" && self.frames.last().is_some_and(|f| f.resume.is_none()) {
                    self.ending(value)?
                } else {
                    // A statement has no value, but it can stop the program.
                    ensure!(value.ty == unit().ty, "expected the end of a block, found {:?}", self.peek());
                    self.eat(";");
                    let slot = self.slot();
                    Expr::bind(slot, value, self.run()?)
                }
            }
        };
        self.shared.depth -= 1;
        self.flush(mark, value)
    }

    /// Where the code goes on after a statement that ends before `after`. Nothing if it is the value of the block.
    fn goes_on(&self, after: usize) -> Option<usize> {
        let value = |f: &Frame| f.resume.is_none() && (self.ts.get(after) == Some(&"}") || f.sink.as_ref().is_some_and(|s| s.after == after));
        let last = self.frames.last().is_some_and(value);
        (!last).then_some(after)
    }

    fn assigns(&self) -> bool {
        let mut n = 1;
        loop {
            if self.ahead(n) == "[" && !self.first[self.pos + n] {
                let mut level = 0;
                loop {
                    match self.ahead(n) {
                        "[" => level += 1,
                        "]" => level -= 1,
                        "" => return false,
                        _ => {}
                    }
                    n += 1;
                    if level == 0 {
                        break;
                    }
                }
            } else if self.ahead(n) == "." && self.ahead(n + 1).starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_') {
                n += 2;
            } else {
                break;
            }
        }
        let op = self.ahead(n);
        is_name(self.peek()) && (op == "=" || (op.len() > 1 && op.ends_with('=') && prec(&op[..op.len() - 1]) >= 6))
    }

    /// `if` inside an expression, after the word.
    fn chosen(&mut self) -> Result<Expr> {
        let (pos, names, frames, steps, tests) = (self.pos, self.names.clone(), self.frames.clone(), self.steps.len(), self.tests.clone());
        let (ret, fence, open, depth) = (self.ret.clone(), self.fence, self.shared.open.len(), self.shared.depth);
        match self.choice() {
            Err(e) if ret.is_some() && !(e.is::<Needs>() || e.is::<Changed>() || e.is::<Around>() || e.is::<Again>() || e.is::<Wider>()) => {
                (self.pos, self.names, self.frames, self.tests) = (pos, names, frames, tests);
                (self.ret, self.fence, self.shared.depth) = (ret, fence, depth);
                self.steps.truncate(steps);
                self.shared.open.truncate(open);
                // The first reason says more, if this fails too.
                self.guarded().map_err(|other| {
                    if other.is::<Needs>() || other.is::<Changed>() || other.is::<Around>() || other.is::<Again>() || other.is::<Wider>() { other } else { e }
                })
            }
            other => other,
        }
    }

    /// `if` with one expression in each arm, which can change something or leave the function. Its effects happen only if the arm runs.
    fn guarded(&mut self) -> Result<Expr> {
        self.deeper()?;
        let names = self.names.len();
        let from = self.pos;
        let c = self.expr(1)?.resolve(&BOOL)?;
        let (test, before) = (self.say(from, self.pos), self.tests.len());
        let slot = self.slot();
        self.steps.push(Step::Let(slot, c));
        let c = Expr::var(slot, BOOL);
        self.tests.extend(test.clone().map(|t| (t, true)));
        let a = self.lone(c.clone())?;
        self.tests.truncate(before);
        self.names.truncate(names);
        self.need("else")?;
        self.tests.extend(test.map(|t| (t, false)));
        let other = Expr { ty: BOOL, kind: Kind::Unary("!".into(), Box::new(c.clone())) };
        let b = self.lone(other)?;
        self.tests.truncate(before);
        self.shared.depth -= 1;
        Expr::choose(c, a, b)
    }

    /// A block of one expression, which runs only if `runs` is true.
    fn lone(&mut self, runs: Expr) -> Result<Expr> {
        let end = self.close(self.pos)?;
        self.need("{")?;
        let (mark, before) = (self.steps.len(), self.names.clone());
        let value = self.whole()?;
        ensure!(self.pos == end, "unsupported block with an effect inside an expression");
        self.pos += 1;
        let steps = self.steps.split_off(mark);
        if !steps.is_empty() {
            self.only(steps, before, runs)?;
        }
        Ok(value)
    }

    fn choice(&mut self) -> Result<Expr> {
        let names = self.names.len();
        let from = self.pos;
        let c = self.expr(1)?.resolve(&BOOL)?;
        let (test, before) = (self.say(from, self.pos), self.tests.len());
        self.tests.extend(test.clone().map(|t| (t, true)));
        let a = self.inner();
        self.tests.truncate(before);
        let a = a?;
        self.names.truncate(names);
        self.need("else")?;
        self.deeper()?;
        self.tests.extend(test.map(|t| (t, false)));
        let b = if self.peek() == "if" { self.sometimes(Self::atom) } else { self.inner() };
        self.tests.truncate(before);
        let b = b?;
        self.shared.depth -= 1;
        Expr::choose(c, a, b)
    }

    /// The value of a statement as an expression of its own. Nothing if its arms have to go on with the code after it,
    /// since they leave, loop or change something.
    fn simple(&mut self) -> Result<Option<Expr>> {
        if matches!(self.peek(), "for" | "loop" | "while") {
            return Ok(None);
        }
        if !matches!(self.peek(), "if" | "match") || self.ret.is_none() {
            return self.whole().map(Some);
        }
        let (pos, names, frames, steps) = (self.pos, self.names.clone(), self.frames.clone(), self.steps.len());
        let (ret, fence, open, depth) = (self.ret.clone(), self.fence, self.shared.open.len(), self.shared.depth);
        let tests = self.tests.clone();
        match self.whole() {
            Ok(value) => Ok(Some(value)),
            Err(e) if e.is::<Needs>() || e.is::<Changed>() || e.is::<Around>() || e.is::<Again>() || e.is::<Wider>() => Err(e),
            Err(_) => {
                (self.pos, self.names, self.frames, self.tests) = (pos, names, frames, tests);
                (self.ret, self.fence, self.shared.depth) = (ret, fence, depth);
                self.steps.truncate(steps);
                self.shared.open.truncate(open);
                Ok(None)
            }
        }
    }

    /// Read a value whose arms go on with the code after it.
    fn through(&mut self, ty: Option<Ty>, into: Into) -> Result<Expr> {
        let at = self.pos;
        ensure!(self.ret.is_some(), "unsupported {} inside an expression", self.peek());
        let (names, frames, steps) = (self.names.clone(), self.frames.clone(), self.steps.len());
        let (fresh, depth) = (self.shared.fresh.len(), self.shared.depth);
        loop {
            let word = self.peek();
            let after = match word {
                "if" => self.after_if()?,
                "match" => self.after(at + 1)?,
                _ => self.after_loop()?,
            };
            let known = ty.clone().or(self.sunk.get(&at).cloned());
            let sink = Sink { at, after, names: names.len(), frames: frames.len(), ty: known, into: into.clone() };
            self.frames.push(Frame { names: names.len(), resume: None, turn: None, sink: Some(Rc::new(sink)), defers: vec![] });
            let value = match word {
                "if" => self.branch(None, None)?,
                "match" => self.matching(None, None)?,
                _ => self.looping()?,
            };
            if !self.untyped.remove(&at) {
                return Ok(value);
            }
            ensure!(self.sunk.contains_key(&at), "the value of the {word} needs a type");
            (self.pos, self.names, self.frames) = (at, names.clone(), frames.clone());
            self.steps.truncate(steps);
            self.shared.fresh.truncate(fresh);
            self.shared.depth = depth;
        }
    }

    /// One arm has this value. Go on with the code after the statement that takes it.
    fn sink(&mut self, sink: &Sink, value: Expr) -> Result<Expr> {
        self.frames.truncate(sink.frames);
        let ty = match &sink.ty {
            Some(ty) => ty.clone(),
            None if value.ty.open() => {
                // Only the type of another arm counts in this round.
                self.untyped.insert(sink.at);
                let way = self.ret.clone().context("a value outside of a function")?;
                return Ok(if self.check.is_some() { Expr::truth(true) } else { way.full.zero() });
            }
            None => value.ty.clone(),
        };
        self.sunk.insert(sink.at, ty.clone());
        let value = value.resolve(&ty)?;
        self.names.truncate(sink.names);
        self.pos = sink.after;
        let mark = self.steps.len();
        let rest = match &sink.into {
            Into::Name(at) => {
                let slot = self.bind(self.ts[*at], ty)?;
                self.eat(";");
                Expr::bind(slot, value, self.run()?)
            }
            Into::Pattern(start, end) => self.fits(*start, *end, value, None)?,
            Into::Place(spot) => {
                self.change(spot, value)?;
                self.eat(";");
                self.run()?
            }
        };
        self.flush(mark, rest)
    }

    /// The position after a loop, with its `else` if it has one.
    fn after_loop(&mut self) -> Result<usize> {
        let (pos, names, steps) = (self.pos, self.names.clone(), self.steps.len());
        let word = self.take()?;
        let end = match word {
            "while" => self.after(self.pos)?,
            "loop" => self.close(self.pos)? + 1,
            _ => {
                self.take()?;
                self.need("in")?;
                self.eat("move");
                self.whole()?;
                if self.eat(".") {
                    self.need(".")?;
                    self.eat("=");
                    self.whole()?;
                }
                self.close(self.pos)? + 1
            }
        };
        (self.pos, self.names) = (pos, names);
        self.steps.truncate(steps);
        self.after_else(end)
    }

    fn after_else(&self, end: usize) -> Result<usize> {
        if self.ts.get(end) == Some(&"else") { Ok(self.close(end + 1)? + 1) } else { Ok(end) }
    }

    fn local(&mut self) -> Result<Expr> {
        self.need("let")?;
        if is_name(self.peek()) && matches!(self.ahead(1), "=" | ":") {
            let at = self.pos;
            let name = self.ident()?;
            let annotation = if self.eat(":") { Some(self.ty()?) } else { None };
            self.need("=")?;
            self.eat("move");
            let from = self.pos;
            let Some(init) = self.simple()? else { return self.through(annotation, Into::Name(at)) };
            let says = self.say(from, self.pos).map(wrap);
            let ty = annotation.unwrap_or_else(|| init.ty.clone());
            let init = self.fit(init, &ty)?;
            let slot = self.bind(name, ty)?;
            if init.place() {
                self.starts.push((slot, init.clone()));
            }
            self.names.last_mut().context("a name")?.says = says;
            self.eat(";");
            return Ok(Expr::bind(slot, init, self.run()?));
        }
        // The pattern needs the type of the value, which comes after it.
        let start = self.pos;
        self.pos = self.find(start, &["=", ":"])?;
        let end = self.pos;
        let annotation = if self.eat(":") { Some(self.ty()?) } else { None };
        self.need("=")?;
        self.eat("move");
        let from = self.pos;
        let Some(init) = self.simple()? else { return self.through(annotation, Into::Pattern(start, end)) };
        let told = self.say(from, self.pos).map(wrap);
        let ty = annotation.unwrap_or_else(|| init.ty.clone());
        self.fits(start, end, init.resolve(&ty)?, told)
    }

    /// `let PATTERN = value`. The code after the value comes next.
    fn fits(&mut self, start: usize, end: usize, init: Expr, told: Option<String>) -> Result<Expr> {
        let after = self.pos;
        let names = self.names.clone();
        let slot = self.slot();
        let place = Expr::var(slot, init.ty.clone());
        self.pos = start;
        let test = self.about(told.clone(), &place)?;
        ensure!(self.pos == end, "unsupported pattern");
        self.pos = after;
        let Some(test) = test else {
            self.eat(";");
            return Ok(Expr::bind(slot, init, self.run()?));
        };
        self.need("else")?;
        let open = self.pos;
        let frames = self.frames.clone();
        self.pos = self.close(open)? + 1;
        let (asked, before) = (self.fitting(told.as_ref(), start, end), self.tests.len());
        self.tests.extend(asked.clone().map(|t| (t, true)));
        let fits = self.run()?;
        self.tests.truncate(before);
        self.tests.extend(asked.map(|t| (t, false)));
        self.names = names;
        self.frames = frames;
        self.pos = open;
        // Blood lets this block only leave the function, so it goes on nowhere.
        let count = self.names.len();
        let other = self.arm(Some(self.ts.len()), count)?;
        self.tests.truncate(before);
        Ok(Expr::bind(slot, init, Expr::choose(test, fits, other)?))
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
        let (pos, names, steps) = (self.pos, self.names.clone(), self.steps.len());
        self.pos = at;
        self.expr(1)?;
        let end = self.close(self.pos)? + 1;
        (self.pos, self.names) = (pos, names);
        self.steps.truncate(steps);
        Ok(end)
    }

    /// Each arm goes on with the code after the whole if, unless it returns.
    /// `bare` is the number of names outside of an arm of a `match` that is this `if` without braces.
    fn branch(&mut self, resume: Option<usize>, bare: Option<usize>) -> Result<Expr> {
        self.deeper()?;
        self.need("if")?;
        let (count, mark, from) = (self.names.len(), self.steps.len(), self.pos);
        let c = self.expr(1)?.resolve(&BOOL)?;
        let (test, before) = (self.say(from, self.pos), self.tests.len());
        self.tests.extend(test.clone().map(|t| (t, true)));
        // The condition can change a local for both arms. Its patterns name parts for the first alone.
        let (names, frames) = (self.names[..count].to_vec(), self.frames.clone());
        let end = self.close(self.pos)?;
        let outer = bare.unwrap_or(names.len());
        let a = self.arm(resume, outer);
        self.tests.truncate(before);
        let a = a?;
        self.tests.extend(test.map(|t| (t, false)));
        self.names = names.clone();
        self.frames = frames.clone();
        self.pos = end + 1;
        let b = if self.eat("else") {
            if self.peek() == "if" { self.branch(resume, bare)? } else { self.arm(resume, outer)? }
        } else if bare.is_none() {
            self.run()?
        } else if let Some(resume) = resume {
            self.names.truncate(outer);
            self.pos = resume;
            self.run()?
        } else {
            self.ending(unit())?
        };
        self.tests.truncate(before);
        self.names = names;
        self.frames = frames;
        self.shared.depth -= 1;
        let value = Expr::choose(c, a, b)?;
        self.flush(mark, value)
    }

    /// The first arm that fits. Blood has checked that one does, so the last needs no test.
    fn matching(&mut self, resume: Option<usize>, bare: Option<usize>) -> Result<Expr> {
        self.deeper()?;
        self.need("match")?;
        let from = self.pos;
        let value = self.whole()?;
        let told = self.say(from, self.pos).map(wrap);
        let (before, mut earlier) = (self.tests.len(), vec![]);
        ensure!(!value.ty.open(), "a match needs a value of known type");
        let slot = self.slot();
        let place = if value.place() { value.clone() } else { Expr::var(slot, value.ty.clone()) };
        let (names, frames) = (self.names.clone(), self.frames.clone());
        let outer = bare.unwrap_or(names.len());
        self.need("{")?;
        let mut arms = vec![];
        let mut guarded = false;
        while !self.eat("}") {
            self.either = false;
            let start = self.steps.len();
            let mut asked = vec![];
            let first = self.pos;
            let mut test = self.about(told.clone(), &place)?;
            let asks = self.fitting(told.as_ref(), first, self.pos);
            guarded = self.eat("if");
            if test.is_some() {
                self.tests.extend(asks.clone().map(|t| (t, true)));
            } else if earlier.len() <= FEW {
                // With more arms before it this would be longer than anyone wants to read.
                self.tests.extend(earlier.iter().cloned().map(|t| (t, false)));
            }
            if !guarded {
                earlier.extend(asks);
            }
            // Blood tries the next alternative if the condition fails, so the names would depend on it.
            ensure!(!(guarded && self.either), "unsupported condition after alternatives with names");
            if guarded {
                // It runs if the pattern fits, and no arm before this one did.
                let before = self.names.clone();
                let guard = self.expr(1)?.resolve(&BOOL)?;
                asked = self.steps.split_off(start);
                if !asked.is_empty() {
                    self.only(std::mem::take(&mut asked), before, test.clone().unwrap_or(Expr::truth(true)))?;
                    asked = self.steps.split_off(start);
                    let same = |(a, b): (&Name, &Name)| !matches!((&a.value.kind, &b.value.kind), (Kind::Var(a), Kind::Var(b)) if a != b);
                    ensure!(names.iter().zip(&self.names).all(same), "unsupported change in the condition of an arm");
                }
                test = both(test, Some(guard))?;
            }
            self.need("=>")?;
            let mark = self.steps.len();
            let body = match self.peek() {
                "{" => {
                    let end = self.close(self.pos)?;
                    let body = self.arm(resume, outer)?;
                    self.pos = end + 1;
                    body
                }
                "break" | "continue" => {
                    let (body, end) = self.jump()?;
                    self.pos = end;
                    body
                }
                "return" | "fail" => self.returned()?,
                word => {
                    let at = self.pos;
                    let Some(value) = self.simple()? else {
                        ensure!(matches!(word, "if" | "match"), "unsupported {word} as an arm");
                        let end = if word == "if" { self.after_if()? } else { self.after(at + 1)? };
                        ensure!(self.first[end] || matches!(self.ts[end], "," | "}"), "unsupported operator after an arm");
                        let body = if word == "if" { self.branch(resume, Some(outer))? } else { self.matching(resume, Some(outer))? };
                        let body = self.flush(mark, body)?;
                        (self.pos, self.names, self.frames) = (end, names.clone(), frames.clone());
                        if !self.eat(",") {
                            self.eat(";");
                        }
                        self.tests.truncate(before);
                        arms.push((test, body, asked));
                        continue;
                    };
                    if let Some(resume) = resume {
                        ensure!(value.ty == unit().ty, "unsupported value of a statement");
                        let slot = self.slot();
                        self.names.truncate(outer);
                        let end = std::mem::replace(&mut self.pos, resume);
                        let rest = self.run()?;
                        self.pos = end;
                        Expr::bind(slot, value, rest)
                    } else {
                        let end = self.pos;
                        let value = self.ending(value)?;
                        self.pos = end;
                        value
                    }
                }
            };
            let body = self.flush(mark, body)?;
            self.names = names.clone();
            self.frames = frames.clone();
            if !self.eat(",") {
                self.eat(";");
            }
            self.tests.truncate(before);
            arms.push((test, body, asked));
        }
        ensure!(!guarded, "unsupported condition on the last arm of a match");
        let mut all = arms.pop().context("a match without arms")?.1;
        for (test, body, asked) in arms.into_iter().rev() {
            all = if let Some(test) = test { Expr::choose(test, body, all)? } else { body };
            let mark = self.steps.len();
            self.steps.extend(asked);
            all = self.flush(mark, all)?;
        }
        self.shared.depth -= 1;
        Ok(if value.place() { all } else { Expr::bind(slot, value, all) })
    }
}

/// A loop, as one turn from any state that its invariant admits. The code after it starts from such a state too.
struct Turn {
    /// The place of the loop in the text.
    at: usize,
    /// How many names there are outside of the body, and their values at the start of the turn.
    names: Vec<Expr>,
    after: usize,
    /// How much was written before the turn.
    start: usize,
    heads: Vec<Head>,
    guesses: Vec<(usize, Guess)>,
    /// The number of the head that counts the turns.
    counter: Option<usize>,
    /// Names of which turns change only a part, as a whole at the start of the turn: the slot, the name and the value.
    wholes: Vec<(usize, usize, Expr)>,
}

/// A value that turns change: before the loop, and at the start of any turn.
struct Head {
    name: Option<usize>,
    /// The part of the name. The rest of it stays as it is, and each turn has to show that.
    part: Vec<usize>,
    text: String,
    first: Expr,
    slot: usize,
}

/// What may hold before every turn. Only what a proof confirms at the start and after each turn is used.
enum Guess {
    /// A part of a head against the same part before the loop.
    Since(usize, Vec<usize>, &'static str),
    /// The same for the length of a sequence.
    Length(usize, Vec<usize>, &'static str),
    /// The first is at most the second.
    Bound(Expr, Expr),
    Against(usize, &'static str, usize),
    /// Something else that can't trap.
    Holds(Expr),
    /// A sequence has as many elements as the count of turns says.
    Pace(usize, Vec<usize>, usize),
}

/// This function calls one with a loop, so it needs the same form.
#[derive(Debug)]
struct Around(String);

impl std::fmt::Display for Around {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{} calls a function with a loop", self.0)
    }
}

impl std::error::Error for Around {}

/// What a called function has that Box can't read.
#[derive(Debug)]
struct Within(String);

impl std::fmt::Display for Within {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Within {}

/// This function leads back to itself.
#[derive(Debug)]
struct Again(String);

impl std::fmt::Display for Again {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{} calls itself", self.0)
    }
}

impl std::error::Error for Again {}

/// A function with a loop writes more of its parameters than its calls took into account.
#[derive(Debug)]
struct Wider(String);

impl std::fmt::Display for Wider {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{} writes other parts of its parameters", self.0)
    }
}

impl std::error::Error for Wider {}

/// Parts of parameters, each with the place of its parameter.
type Parts = Vec<(usize, Vec<usize>)>;

thread_local! {
    /// What the functions with loops write, as far as the readings so far have shown. Each reading checks it again.
    /// Which guesses about its loops hold in a function on its own, by its name and text. For its callers that is a hint.
    static HINTS: RefCell<BTreeMap<(String, String), BTreeSet<usize>>> = const { RefCell::new(BTreeMap::new()) };
    static WRITES: RefCell<BTreeMap<String, Parts>> = const { RefCell::new(BTreeMap::new()) };
}

fn writes(name: &str) -> Option<Parts> {
    WRITES.with_borrow(|w| w.get(name).cloned())
}

/// The parts of one parameter.
fn of_one(all: &Parts, at: usize) -> Vec<Vec<usize>> {
    apart_from(all.iter().filter(|(i, _)| *i == at).map(|(_, part)| part.clone()))
}

/// A name turned out to change in the loop at this place.
#[derive(Debug)]
struct Changed(usize);

impl std::fmt::Display for Changed {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "unsupported change in a loop")
    }
}

impl std::error::Error for Changed {}

fn words(ty: &Ty, path: &mut Vec<usize>, all: &mut Vec<Vec<usize>>) {
    match ty {
        Ty::Word(_) | Ty::Seq(_) => all.push(path.clone()),
        Ty::Tuple(_) | Ty::Struct(_) => {
            for (i, t) in ty.parts().iter().enumerate() {
                path.push(i);
                words(t, path, all);
                path.pop();
            }
        }
        _ => {}
    }
}

/// A number for a function, in the numbers of its guesses.
fn owner(name: &str) -> usize {
    name.bytes().fold(0xcbf2_9ce4u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193)) as usize
}

/// Each of these parts once, without those inside of another one.
fn apart_from(parts: impl Iterator<Item = Vec<usize>>) -> Vec<Vec<usize>> {
    let all = parts.collect::<BTreeSet<_>>();
    // In this order a part follows those that it is inside of.
    all.into_iter().fold(vec![], |mut kept: Vec<Vec<usize>>, part| {
        if !kept.iter().any(|k| part.starts_with(k)) {
            kept.push(part);
        }
        kept
    })
}

/// The largest parts of this type that have none of the written ones in them.
fn others(ty: &Ty, written: &[Vec<usize>], path: &mut Vec<usize>, all: &mut Vec<Vec<usize>>) {
    if written.iter().any(|w| path.starts_with(w)) {
        return;
    }
    if !written.iter().any(|w| w.starts_with(path)) {
        all.push(path.clone());
        return;
    }
    for (i, t) in ty.parts().iter().enumerate() {
        path.push(i);
        others(t, written, path, all);
        path.pop();
    }
}

/// This value, if all of `now` outside of the written parts is as it was then.
fn unchanged(now: &Expr, then: &Expr, written: &[Vec<usize>], value: Expr) -> Result<Expr> {
    let mut rest = vec![];
    others(&now.ty, written, &mut vec![], &mut rest);
    rest.iter().rev().try_fold(value, |value, part| {
        let [a, b] = [through(now, part)?, through(then, part)?].map(Box::new);
        Ok(Expr::assert(Expr { ty: BOOL, kind: Kind::Binary("same".into(), a, b) }, value))
    })
}

fn part_name_of(ty: &Ty, i: usize) -> String {
    if let Ty::Struct(s) = ty { s.fields[i].name.clone() } else { i.to_string() }
}

fn through(e: &Expr, path: &[usize]) -> Result<Expr> {
    path.iter().try_fold(e.clone(), |e, &i| e.part(i))
}

impl Turn {
    fn holds(&self, guess: &Guess, state: &[Expr]) -> Result<Expr> {
        let part = |e: &Expr, path: &[usize]| path.iter().try_fold(e.clone(), |e, &i| e.part(i));
        match guess {
            Guess::Since(k, path, op) => part(&state[*k], path)?.binary(op, part(&self.heads[*k].first, path)?),
            Guess::Length(k, path, op) => part(&state[*k], path)?.len().binary(op, part(&self.heads[*k].first, path)?.len()),
            Guess::Bound(a, b) => self.now(a, state).context("a guess")?.binary("<=", self.now(b, state).context("a guess")?),
            Guess::Holds(e) => self.now(e, state).context("a guess"),
            Guess::Against(k, op, other) => state[*k].clone().binary(op, state[*other].clone()),
            Guess::Pace(k, path, other) => part(&state[*k], path)?.len().binary("==", state[*other].clone()),
        }
    }

    /// A part of a value that a loop opens only in parts, as the open part or the one before the loop.
    fn reduced(&self, e: &Expr) -> Option<Expr> {
        let Kind::Field(of, i) = &e.kind else { return None };
        let of = match &of.kind {
            Kind::Var(slot) => self.wholes.iter().find(|w| w.0 == *slot)?.2.clone(),
            _ => self.reduced(of)?,
        };
        match of.kind {
            Kind::Tuple(mut items) => Some(items.swap_remove(*i)),
            _ => of.part(*i).ok(),
        }
    }

    /// This expression in another state. Nothing if it needs a value from inside the turn.
    fn now(&self, e: &Expr, state: &[Expr]) -> Option<Expr> {
        let kind = match &e.kind {
            Kind::Var(slot) => {
                if let Some(k) = self.heads.iter().position(|h| h.slot == *slot) {
                    return Some(state[k].clone());
                }
                // Only parts of such a value are asked for.
                if self.wholes.iter().any(|w| w.0 == *slot) {
                    return None;
                }
                let last = self.heads.iter().map(|h| h.slot).max();
                if last.is_some_and(|last| *slot > last) {
                    return None;
                }
                Kind::Var(*slot)
            }
            Kind::Lit(n) => Kind::Lit(*n),
            Kind::Field(inner, i) => match self.reduced(e) {
                Some(e) => return self.now(&e, state),
                None => Kind::Field(Box::new(self.now(inner, state)?), *i),
            },
            Kind::Len(e) => Kind::Len(Box::new(self.now(e, state)?)),
            Kind::Unary(op, e) => Kind::Unary(op.clone(), Box::new(self.now(e, state)?)),
            Kind::Binary(op, a, b) if e.quiet() => Kind::Binary(op.clone(), Box::new(self.now(a, state)?), Box::new(self.now(b, state)?)),
            Kind::If(c, a, b) => Kind::If(Box::new(self.now(c, state)?), Box::new(self.now(a, state)?), Box::new(self.now(b, state)?)),
            Kind::Let(slot, a, b) => Kind::Let(*slot, Box::new(self.now(a, state)?), Box::new(self.now(b, state)?)),
            _ => return None,
        };
        Some(Expr { ty: e.ty.clone(), kind })
    }
}

impl<'a> Reader<'a, '_> {
    /// Find by trying which names the turns change, and then read the loop with them.
    fn looping(&mut self) -> Result<Expr> {
        let at = self.pos;
        ensure!(self.ret.is_some(), "unsupported {} inside an expression", self.peek());
        ensure!(self.check.is_some(), "a loop without its function");
        let (names, frames, steps) = (self.names.clone(), self.frames.clone(), self.steps.len());
        let (fresh, depth) = (self.shared.fresh.len(), self.shared.depth);
        loop {
            match self.turns() {
                Err(e) if e.downcast_ref::<Changed>().is_some_and(|c| c.0 == at) => {
                    (self.pos, self.names, self.frames) = (at, names.clone(), frames.clone());
                    self.steps.truncate(steps);
                    self.shared.fresh.truncate(fresh);
                    self.shared.depth = depth;
                }
                other => return other,
            }
        }
    }

    fn fresh(&mut self, text: String, ty: &Ty) -> usize {
        let slot = self.slot();
        self.shared.fresh.push((text, slot, ty.clone()));
        slot
    }

    fn turns(&mut self) -> Result<Expr> {
        self.deeper()?;
        let at = self.pos;
        let word = self.take()?;
        // What a `for` walks is evaluated once, before the first turn.
        let mut range = None;
        let mut item = None;
        let mut alias = None;
        // What the count is in the last turn. A condition for that turn is often one for all.
        let mut last = None;
        if word == "for" {
            let name = if self.eat("_") { None } else { Some(self.ident()?) };
            ensure!(self.eat("in"), "unsupported pattern in a for");
            let start = self.pos;
            let mut from = if self.eat("mut") {
                // The name is another one for the element, so a write reaches the sequence at once.
                let (value, spot) = self.target()?;
                ensure!(spot.1.iter().all(|at| matches!(at, At::Part(_))), "unsupported for over mut elements");
                ensure!(value.ty.element().is_some(), "unsupported for over mut {}", value.ty);
                alias = Some(spot);
                value
            } else {
                self.eat("move");
                self.whole()?
            };
            let (mut to, mut closed) = (None, false);
            let said = self.say(start, self.pos);
            if self.eat(".") {
                self.need(".")?;
                closed = self.eat("=");
                let mark = self.steps.len();
                let start = self.pos;
                to = Some(self.whole()?);
                last = self.highest(said, (start, self.pos), closed);
                self.keep(mark, [&mut from])?;
            }
            let to = if let Some(to) = to {
                item = name.map(|n| (n, None));
                let w = from.word()?.max(to.word()?);
                ensure!(w > 1 || name.is_none(), "the range of {} needs a type", name.unwrap_or("_"));
                let ty = Ty::Word(w.max(64 * u8::from(w == 0)));
                from = from.resolve(&ty)?;
                to.resolve(&ty)?
            } else {
                ensure!(from.ty.element().is_some(), "unsupported for over {}", from.ty);
                let slot = self.slot();
                let whole = Expr::var(slot, from.ty.clone());
                self.steps.push(Step::Let(slot, from));
                item = name.map(|n| (n, Some(whole.clone())));
                from = Expr { ty: Ty::Word(64), kind: Kind::Lit(0) };
                whole.len()
            };
            let mut keep = |e: Expr| {
                let (slot, ty) = (self.slot(), e.ty.clone());
                self.steps.push(Step::Let(slot, e));
                Expr::var(slot, ty)
            };
            range = Some((keep(from), keep(to), closed));
        }
        let count = self.names.len();
        let after = if word == "while" { self.after(self.pos)? } else { self.close(self.pos)? + 1 };
        let done = self.after_else(after)?;
        ensure!(done == after || word == "for", "unsupported else after a {word}");
        let next = self.goes_on(done);
        let number = self.ts[..at].iter().filter(|t| matches!(**t, "while" | "for" | "loop")).count() + 1;
        let start = self.wrote.len();
        let (mut heads, mut wholes, mut few) = (vec![], vec![], vec![]);
        let old = self.names.iter().map(|n| n.says.clone()).collect::<Vec<_>>();
        for (name, (ty, parts)) in self.changed.get(&at).cloned().unwrap_or_default() {
            let first = self.names[name].value.clone().resolve(&ty)?;
            let text = self.names[name].text.to_owned();
            if !parts.iter().any(Vec::is_empty) && first.place() {
                let mut whole = first.clone();
                for part in parts {
                    let first = through(&first, &part)?;
                    let mut text = text.clone();
                    let mut of = ty.clone();
                    for &i in &part {
                        text = format!("{text}.{}", part_name_of(&of, i));
                        of = of.parts()[i].clone();
                    }
                    let slot = self.fresh(format!("{text} in loop {number}"), &of);
                    let way = part.iter().map(|&i| At::Part(i)).collect::<Vec<_>>();
                    whole = whole.with(&way, Expr::var(slot, of))?;
                    let (at, value) = (self.slot(), whole);
                    whole = Expr::var(at, ty.clone());
                    self.steps.push(Step::Let(at, value.clone()));
                    wholes.push((at, name, value));
                    few.push(text.clone());
                    heads.push(Head { name: Some(name), part, text, first, slot });
                }
                // The name gets a slot of its own also if no part is open.
                let slot = self.slot();
                self.names[name].value = Expr::var(slot, ty);
                self.names[name].says = old[name].as_ref().map(|says| format!("{TURN}{says}"));
                self.steps.push(Step::Let(slot, whole.clone()));
                wholes.push((slot, name, whole));
                continue;
            }
            let slot = self.fresh(format!("{text} in loop {number}"), &ty);
            self.names[name].value = Expr::var(slot, ty);
            // What the first turn needs is always needed.
            self.names[name].says = old[name].as_ref().map(|says| format!("{TURN}{says}"));
            heads.push(Head { name: Some(name), part: vec![], text, first, slot });
        }
        let mut counter = None;
        let mut turn = None;
        if let Some((from, _, closed)) = &range {
            let text = item.as_ref().map_or("the count", |(n, _)| *n).to_owned();
            let slot = self.fresh(format!("{text} in loop {number}"), &from.ty);
            turn = Some(Expr::var(slot, from.ty.clone()));
            // The last value of a closed range can have no next one, so that count stays out of the invariant.
            if !closed {
                counter = Some(heads.len());
                heads.push(Head { name: None, part: vec![], text, first: from.clone(), slot });
            }
        }
        let head = heads.iter().map(|h| Expr::var(h.slot, h.first.ty.clone())).collect::<Vec<_>>();
        let first = heads.iter().map(|h| h.first.clone()).collect::<Vec<_>>();
        let names = self.names.iter().map(|n| n.value.clone()).collect();
        let mut this = Turn { at, names, after: done, heads, guesses: vec![], counter, wholes, start };

        let mark = self.steps.len();
        let test = match word {
            "while" => Some(self.expr(1)?.resolve(&BOOL)?),
            _ => None,
        };
        let outside = self.names[..count].to_vec();
        let exit = self.exit();
        let tests = self.tests.len();
        if word == "while"
            && self.ts[at + 2] == "<"
            && let Some(name) = self.names[..count].iter().rposition(|n| n.text == self.ts[at + 1])
            && this.heads.iter().any(|h| h.name == Some(name))
        {
            let end = self.find(at + 3, &["&&", "||", "{"])?;
            if self.ts[end] != "||"
                && let Some((top, test)) = self.highest(old[name].clone(), (at + 3, end), false)
            {
                self.names[name].says = Some(top);
                self.tests.extend(test);
            }
        }
        self.guess(&mut this, [test.clone().map(|t| (t, true)), exit.map(|t| (t, false))], &range);
        let mut header = spelling(&self.ts[at..self.pos]);
        if !few.is_empty() {
            header = format!("{header}`, which writes only `{}", few.join("`, `"));
        }
        self.shared.lengths.extend(this.guesses.iter().filter_map(|(id, g)| matches!(g, Guess::Length(_, _, "==")).then_some(*id)));
        let note = this.guesses.iter().map(|(id, g)| (*id, self.tell(&this, g))).collect();
        let owner = self.shared.open.last().cloned().unwrap_or_default();
        let of = if self.shared.open.len() > 1 { format!(" of {owner}") } else { String::new() };
        self.shared.loops.insert((owner, at), (format!("loop {number}{of}, `{header}`"), note));
        let known = this.guesses.iter().filter(|(id, _)| self.shared.active.contains(id));
        let known = known.map(|(id, g)| Ok((*id, this.holds(g, &first)?, this.holds(g, &head)?))).collect::<Result<Vec<_>>>()?;

        let frames = self.frames.clone();
        let this = Rc::new(this);
        // The block of a turn never gives a value, so what stands last in it is a statement.
        self.frames.push(Frame { names: count, resume: Some(usize::MAX), turn: Some(this), sink: None, defers: vec![] });
        self.need("{")?;
        let mut element = None;
        let mut top = None;
        if let Some((says, test)) = last {
            top = Some(says);
            self.tests.extend(test);
        }
        if let (Some((name, whole)), Some(turn)) = (&item, &turn) {
            let value = match whole {
                Some(whole) if alias.is_some() => whole.clone(),
                Some(whole) => {
                    let value = whole.clone().at(turn.clone())?;
                    let slot = self.slot();
                    let place = Expr::var(slot, value.ty.clone());
                    element = Some((slot, value));
                    place
                }
                None => turn.clone(),
            };
            self.name(name, value)?;
            if whole.is_none() {
                self.names.last_mut().context("a name")?.says = top;
            }
            if let Some((index, mut path)) = alias {
                path.push(At::Item(turn.clone()));
                self.names.last_mut().context("a name")?.alias = Some((index, path));
            }
        }
        let mut body = self.run()?;
        self.tests.truncate(tests);
        if let Some((slot, value)) = element {
            body = Expr::bind(slot, value, body);
        }
        let test = if let (Some((from, to, closed)), Some(turn)) = (range, turn) {
            if closed {
                let inside = from.binary("<=", turn.clone())?.binary("&&", turn.binary("<=", to)?)?;
                body = Expr::choose(inside, body, Expr::truth(true))?;
                let more = self.fresh(format!("more in loop {number}"), &BOOL);
                Some(Expr::var(more, BOOL))
            } else {
                Some(turn.binary("<", to)?)
            }
        } else {
            test
        };
        let mut value = body;
        if let Some(test) = test {
            (self.names, self.frames, self.pos) = (outside, frames, after);
            let rest = if done == after && self.frames.last().is_some_and(|f| f.sink.as_ref().is_some_and(|s| s.after == after)) {
                // Without an `else` such a loop has no value but the empty one.
                self.ending(unit())?
            } else if done == after {
                self.run()?
            } else {
                self.pos += 1;
                self.arm(next, count)?
            };
            value = Expr::choose(test, value, rest)?;
        }
        value = self.flush(mark, value)?;
        for (_, _, holds) in known.iter().rev() {
            value = Expr::choose(holds.clone(), value, Expr::truth(true))?;
        }
        for (id, start, _) in known.into_iter().rev() {
            value = self.oblige(id, start, value);
        }
        self.shared.depth -= 1;
        Ok(value)
    }

    /// The condition of an `if` that stands first in the block and only leaves the loop.
    fn exit(&mut self) -> Option<Expr> {
        let (pos, names, steps, depth) = (self.pos, self.names.clone(), self.steps.len(), self.shared.depth);
        let open = self.shared.open.len();
        let mut found = None;
        if self.eat("{") && self.eat("if") {
            let test = self.expr(1);
            if self.peek() == "{" && matches!(self.ahead(1), "break" | "return" | "fail") {
                found = test.ok().filter(|e| e.ty == BOOL);
            }
        }
        (self.pos, self.names) = (pos, names);
        self.steps.truncate(steps);
        self.shared.open.truncate(open);
        self.shared.depth = depth;
        found
    }

    fn oblige(&self, id: usize, holds: Expr, value: Expr) -> Expr {
        if self.shared.only.is_none_or(|only| only == id) { Expr::assert(holds, value) } else { value }
    }

    /// The end of a turn. The next one starts from this state.
    fn turned(&mut self, turn: &Turn) -> Result<Expr> {
        for (i, (old, now)) in turn.names.iter().zip(&self.names).enumerate() {
            let same = match (&old.kind, &now.value.kind) {
                (Kind::Var(a), Kind::Var(b)) => a == b,
                (Kind::Var(_), _) | (_, Kind::Var(_)) => false,
                _ => true,
            };
            if same {
                continue;
            }
            let known = turn.wholes.iter().any(|w| w.1 == i) || turn.heads.iter().any(|h| h.name == Some(i));
            let wrote = apart_from(self.wrote[turn.start..].iter().filter(|(name, _)| *name == i).map(|(_, part)| part.clone()));
            let open = |part: &Vec<usize>| turn.heads.iter().any(|h| h.name == Some(i) && part.starts_with(&h.part));
            if !known || !wrote.iter().all(open) {
                let ty = now.value.ty.clone();
                ensure!(!ty.open(), "the literal in {} needs a type", now.text);
                let parts = &mut self.changed.entry(turn.at).or_default().entry(i).or_insert((ty, vec![])).1;
                *parts = apart_from(std::mem::take(parts).into_iter().chain(wrote));
                bail!(Changed(turn.at));
            }
        }
        let mut state = vec![];
        for (k, h) in turn.heads.iter().enumerate() {
            state.push(match h.name {
                Some(name) => through(&self.names[name].value, &h.part)?,
                None => {
                    ensure!(turn.counter == Some(k), "a head without a name");
                    Expr::var(h.slot, h.first.ty.clone()).binary("+", Expr::number(1))?
                }
            });
        }
        let mut value = Expr::truth(true);
        for (id, guess) in turn.guesses.iter().rev().filter(|(id, _)| self.shared.active.contains(id)) {
            value = self.oblige(*id, turn.holds(guess, &state)?, value);
        }
        // The record of what is written only says where to look. This is what shows that nothing else changed.
        for (at, (slot, name, _)) in turn.wholes.iter().enumerate() {
            if turn.wholes[at + 1..].iter().any(|w| w.1 == *name) {
                continue;
            }
            let now = &self.names[*name].value;
            let written = turn.heads.iter().filter(|h| h.name == Some(*name)).map(|h| h.part.clone()).collect::<Vec<_>>();
            value = unchanged(now, &Expr::var(*slot, now.ty.clone()), &written, value)?;
        }
        Ok(value)
    }

    /// `break` and `continue`.
    /// With the place after the statement itself.
    fn jump(&mut self) -> Result<(Expr, usize)> {
        let word = self.take()?;
        let alone = matches!(self.peek(), "}" | ";" | ",") || self.first[self.pos];
        ensure!(alone || word == "break", "unsupported value of a {word}");
        let value = if alone { None } else { Some(self.whole()?) };
        let end = self.pos;
        let at = self.frames.iter().rposition(|f| f.turn.is_some()).with_context(|| format!("unsupported {word} inside an expression"))?;
        let turn = self.frames[at].turn.clone().context("a turn")?;
        self.frames.truncate(at);
        if word == "continue" {
            return Ok((self.turned(&turn)?, end));
        }
        self.names.truncate(turn.names.len());
        self.pos = turn.after;
        let value = if let Some(value) = value {
            ensure!(self.goes_on(turn.after).is_none(), "unsupported value of a loop that is a statement");
            self.ending(value)?
        } else {
            self.run()?
        };
        Ok((value, end))
    }

    fn guess(&mut self, turn: &mut Turn, tests: [Option<(Expr, bool)>; 2], range: &Option<(Expr, Expr, bool)>) {
        let mut all = vec![];
        for (k, h) in turn.heads.iter().enumerate() {
            let mut paths = vec![];
            words(&h.first.ty, &mut vec![], &mut paths);
            for path in paths {
                let one = path.iter().try_fold(h.first.clone(), |e, &i| e.part(i));
                let Ok(one) = one else { continue };
                if let Ty::Seq(_) = one.ty {
                    all.extend(["==", ">=", "<="].map(|op| Guess::Length(k, path.clone(), op)));
                    if let (Some(count), Ty::Word(64)) = (turn.counter, turn.counter.map_or(BOOL, |c| turn.heads[c].first.ty.clone())) {
                        all.push(Guess::Pace(k, path.clone(), count));
                    }
                    continue;
                }
                all.push(Guess::Since(k, path.clone(), "=="));
                if one.ty != BOOL {
                    all.push(Guess::Since(k, path.clone(), ">="));
                    all.push(Guess::Since(k, path, "<="));
                }
            }
        }
        let state = turn.heads.iter().map(|h| Expr::var(h.slot, h.first.ty.clone())).collect::<Vec<_>>();
        if let (Some(k), Some((_, to, _))) = (turn.counter, range) {
            all.push(Guess::Bound(state[k].clone(), to.clone()));
            for (j, h) in turn.heads.iter().enumerate() {
                if j != k && matches!(h.first.ty, Ty::Word(w) if w > 1) {
                    all.push(Guess::Against(j, "==", k));
                    all.push(Guess::Against(j, "<=", k));
                }
            }
        }
        let mut later = vec![];
        let mut differences = vec![];
        // An index in the condition has to fit in each turn.
        let mut open = tests.iter().flatten().map(|(e, _)| e).collect::<Vec<_>>();
        let (mut inner, mut fit) = (vec![], vec![]);
        while let Some(e) = open.pop() {
            open.extend(e.inner());
            if let Kind::Let(slot, ..) = e.kind {
                inner.push(slot);
            }
            // A test of hi - lo needs lo <= hi even on the last, false test.
            if self.shared.more
                && let Kind::Binary(op, hi, lo) = &e.kind
                && op == "-"
                && matches!(hi.ty, Ty::Word(2..))
                && matches!((&hi.kind, &lo.kind), (Kind::Var(_), Kind::Var(_)))
                && turn.now(hi, &state).is_some()
                && turn.now(lo, &state).is_some()
            {
                differences.push(Guess::Bound((**lo).clone(), (**hi).clone()));
            }
            if let Kind::Index(of, at) = &e.kind
                && let (Some(_), Some(_), Ok(fits)) = (turn.now(of, &state), turn.now(at, &state), (**at).clone().binary("<", (**of).clone().len()))
            {
                fit.push(fits);
            }
        }
        // A value that only an expression has a name for is unknown between two turns.
        fit.retain(|e| !inner.iter().any(|slot| e.names(*slot)));
        let mut seen = std::collections::HashSet::new();
        fit.retain(|e| seen.insert(format!("{e:?}")));
        all.extend(fit.into_iter().map(Guess::Holds));
        // So does what the function asks of the value that a name starts from.
        for (k, h) in turn.heads.iter().enumerate().filter(|(_, h)| matches!(h.first.ty, Ty::Word(2..))) {
            let mut first = &h.first;
            while let Kind::Var(slot) = &first.kind {
                let step = self.steps.iter().find(|s| matches!(s, Step::Let(at, _) if at == slot));
                first = match (step, self.starts.iter().find(|s| s.0 == *slot)) {
                    (Some(Step::Let(_, init)), _) | (_, Some((_, init))) => init,
                    _ => break,
                };
            }
            let Kind::Var(slot) = first.kind else { continue };
            for e in self.given.iter().filter(|e| e.names(slot)) {
                later.push(Guess::Holds(e.clone().within(slot, &state[k])));
            }
        }
        let mut open = tests.iter().flatten().map(|(e, goes)| (e, *goes)).collect::<Vec<_>>();
        while let Some((e, goes)) = open.pop() {
            let Kind::Binary(op, a, b) = &e.kind else { continue };
            let sides = match (op.as_str(), goes) {
                ("&&", true) | ("||", false) => {
                    open.extend([(&**a, goes), (&**b, goes)]);
                    continue;
                }
                ("<", true) | (">=" | ">", false) => vec![(a, b)],
                (">", true) | ("<=" | "<", false) => vec![(b, a)],
                ("!=", true) | ("==", false) => vec![(a, b), (b, a)],
                _ => continue,
            };
            for (a, b) in sides {
                if matches!(a.ty, Ty::Word(w) if w > 1) && turn.now(a, &state).is_some() && turn.now(b, &state).is_some() {
                    all.push(Guess::Bound((**a).clone(), (**b).clone()));
                    // A count that advances at most once per turn can stay below the index.
                    // As for a range, check this at entry and on every back edge.
                    if turn.counter.is_none()
                        && let Kind::Var(slot) = a.kind
                        && let Some(k) = turn.heads.iter().position(|h| h.slot == slot)
                    {
                        for (j, h) in turn.heads.iter().enumerate() {
                            if j != k && h.first.ty == a.ty {
                                later.push(Guess::Against(j, "<=", k));
                            }
                        }
                    }
                }
                // `i + 8 < n` stops holding at the end, where `i <= n` still does.
                if let Kind::Binary(op, x, _) = &a.kind
                    && matches!(op.as_str(), "+" | "*")
                    && turn.now(x, &state).is_some()
                    && turn.now(b, &state).is_some()
                {
                    later.push(Guess::Bound((**x).clone(), (**b).clone()));
                }
            }
        }
        // What was named last before the loop, and stays, may bound what changes. So does a mask.
        for (k, h) in turn.heads.iter().enumerate().filter(|(_, h)| matches!(h.first.ty, Ty::Word(2..))) {
            let same = |e: &&Expr| e.ty == h.first.ty && matches!(e.kind, Kind::Var(slot) if turn.heads.iter().all(|h| h.slot != slot));
            later.extend(turn.names.iter().filter(same).rev().take(4).map(|e| Guess::Bound(state[k].clone(), e.clone())));
        }
        // A large state has more parts than there is room for. Counts, bounds and lengths matter most.
        if all.len() > 48 {
            all.sort_by_key(|g| matches!(g, Guess::Since(..)));
        }
        let most = if self.shared.more { 64 } else { 48 };
        all.truncate(48);
        if self.shared.more {
            all.extend(later);
            all.extend(differences);
        }
        // The same loop has the same numbers each time that the text is read.
        let owner = self.shared.open.last().map_or(0, |n| owner(n));
        let first = (owner << 17) + turn.at * 64;
        turn.guesses = all.into_iter().take(most).enumerate().map(|(i, g)| (first + i, g)).collect();
        // Together, lo <= hi and hi <= its initial value can be inductive
        // even where neither small proof search can establish it alone.
        for (bound, guess) in &turn.guesses {
            let Guess::Bound(lo, hi) = guess else { continue };
            let (Kind::Var(a), Kind::Var(b)) = (&lo.kind, &hi.kind) else { continue };
            if a == b || !turn.heads.iter().any(|h| h.slot == *a) {
                continue;
            }
            if let Some((upper, _)) =
                turn.guesses.iter().find(|(_, g)| matches!(g, Guess::Since(k, path, "<=") if path.is_empty() && turn.heads[*k].slot == *b))
            {
                self.shared.intervals.extend([*bound, *upper]);
                break;
            }
        }
    }

    /// A guess in words.
    fn tell(&self, turn: &Turn, guess: &Guess) -> String {
        fn show(r: &Reader, turn: &Turn, e: &Expr) -> String {
            let named = r.names.iter().find(|n| matches!((&n.value.kind, &e.kind), (Kind::Var(a), Kind::Var(b)) if a == b));
            match &e.kind {
                Kind::Var(slot) => {
                    let head = turn.heads.iter().find(|h| h.slot == *slot).map(|h| h.text.clone());
                    head.or(named.map(|n| n.text.to_owned())).unwrap_or_else(|| "the end of the range".into())
                }
                Kind::Lit(n) => n.to_string(),
                Kind::Field(x, i) => format!("{}.{}", show(r, turn, x), part_name_of(&x.ty, *i)),
                Kind::Len(x) => format!("{}.len()", show(r, turn, x)),
                Kind::Unary(_, x) => show(r, turn, x),
                Kind::Binary(op, a, b) => format!("{} {op} {}", show(r, turn, a), show(r, turn, b)),
                _ => "?".into(),
            }
        }
        match guess {
            Guess::Since(k, path, _) | Guess::Length(k, path, _) | Guess::Pace(k, path, _) => {
                let (mut text, mut ty) = (turn.heads[*k].text.clone(), turn.heads[*k].first.ty.clone());
                for &i in path {
                    text = format!("{text}.{}", part_name_of(&ty, i));
                    ty = ty.parts()[i].clone();
                }
                match guess {
                    Guess::Length(_, _, op) => format!("{text}.len() {op} its length before the loop"),
                    Guess::Pace(_, _, j) => format!("{text}.len() == {}", turn.heads[*j].text),
                    Guess::Since(_, _, op) => format!("{text} {op} its value before the loop"),
                    _ => "?".into(),
                }
            }
            Guess::Bound(a, b) => format!("{} <= {}", show(self, turn, a), show(self, turn, b)),
            Guess::Holds(e) => show(self, turn, e),
            Guess::Against(k, op, j) => format!("{} {op} {}", turn.heads[*k].text, turn.heads[*j].text),
        }
    }
}

fn definition<'a>(shared: &mut Shared<'a>, name: &str, text: &'a str) -> Result<Read> {
    // The clauses can call functions too, and those are read whole.
    let promise = std::mem::take(&mut shared.promise);
    let every = std::mem::take(&mut shared.every);
    let mut r = Reader::open(shared, name, text)?;
    let mut wrap = false;
    let mut exported = None;
    while r.eat("@") {
        if r.eat("cold") {
            continue;
        }
        // The function gets a name for C code. Blood runs the same body, with the same checks of its clauses.
        if r.eat("export") {
            r.need("(")?;
            let symbol = r.take()?;
            ensure!(symbol.len() > 2 && symbol.starts_with('"') && symbol.ends_with('"') && exported.is_none(), "unsupported attribute");
            r.need(")")?;
            exported = Some(symbol.to_owned());
            continue;
        }
        if r.eat("overflow") {
            for t in ["(", "wrap", ")"] {
                r.need(t)?;
            }
            wrap = true;
            continue;
        }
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
    let (mut params, mut slots, mut muts) = (vec![], vec![], vec![]);
    while !r.eat(")") {
        r.eat("move");
        if r.eat("mut") {
            muts.push(params.len());
        }
        let nm = r.ident()?;
        r.need(":")?;
        let ty = r.ty()?;
        slots.push(r.bind(nm, ty.clone())?);
        let depth = r.shared.open.len();
        let says = if depth == 1 { nm.to_owned() } else { format!("\u{1}{depth}.{}\u{2}", params.len()) };
        r.names.last_mut().context("a parameter")?.says = Some(says);
        params.push((nm.to_owned(), ty));
        if !r.eat(",") {
            r.need(")")?;
            break;
        }
    }
    ensure!(params.len() <= 12, "too many parameters");
    let ret = if r.eat("->") { r.ty()? } else { unit().ty };
    if exported.is_some() {
        // A word is the same on both sides of the border to C, and Blood takes a pointer with a length for the slice. Other
        // types are checked or changed on the way in, such as a pointer that mustn't be null, and the body doesn't say that.
        let word = |ty: &Ty, least: u8| matches!(ty, Ty::Word(w) if *w >= least) || ty.signed().is_some();
        for (name, ty) in &params {
            ensure!(word(ty, 1) || matches!(ty, Ty::Seq(of) if word(of, 8)), "unsupported type of {name} in an exported function: {ty}");
        }
        ensure!(word(&ret, 1) || ret == unit().ty, "unsupported result of an exported function: {ret}");
    }
    if r.eat("needs") {
        ensure!(exported.is_none(), "unsupported needs on an exported function");
        r.services()?;
    }
    let mut outcome = None;
    if r.eat("fails") {
        r.need("{")?;
        let one = |name: String, ty: &Ty| (name.clone(), vec![Field { name: "0".into(), ty: ty.clone(), default: None }]);
        let mut variants = vec![one("Ok".into(), &ret)];
        while !r.eat("}") {
            let ty = r.ty()?;
            variants.push(one(ty.to_string(), &ty));
            r.eat(",");
        }
        ensure!(variants.len() > 1, "a function that fails without an error");
        let errors = variants[1..].iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>().join(", ");
        outcome = Some(Rc::new(Enum { name: format!("{OUTCOME}{ret}, {errors}>"), variants, eq: false, hash: false }));
    }
    let first = outcome.clone().map_or(ret.clone(), Ty::Enum);
    let full = if muts.is_empty() { first } else { Ty::Tuple(std::iter::once(first).chain(muts.iter().map(|&i: &usize| params[i].1.clone())).collect()) };
    let way = Rc::new(Way { ret, outcome, muts, full });
    let signature = spelling(&r.ts[head..r.pos]);
    let start = r.pos;
    // Blood takes several clauses of each kind, in any order. It checks every `requires` on entry and every `ensures` on
    // return, each kind in the order of the text. So they say what one clause says with `&&` between them.
    let (mut pre, mut post, mut returned): (Option<Expr>, Option<Expr>, Option<Expr>) = (None, None, None);
    // Where the condition of each `requires` stands among the words, and the words of each clause.
    let mut conditions: Vec<(usize, usize)> = vec![];
    let (mut requires, mut ensures): (Vec<String>, Vec<String>) = (vec![], vec![]);
    let mut contract = vec![];
    let mut clauses = vec![];
    let mut out = None;
    loop {
        let from = r.pos;
        if r.eat("requires") {
            r.asks = true;
            let one = r.sometimes(Reader::whole)?.resolve(&BOOL)?;
            r.asks = false;
            pre = Some(match pre {
                Some(all) => all.binary("&&", one)?,
                None => one,
            });
            conditions.push((from + 1, r.pos));
            let words = spelling(&r.ts[from..r.pos]);
            contract.push(ContractClause { kind: "requires", index: requires.len(), words: words.clone() });
            requires.push(words);
        } else if r.eat("ensures") {
            let out = *out.get_or_insert_with(|| r.slot());
            r.need("{")?;
            let names = r.names.clone();
            let all = Expr::var(out, way.full.clone());
            // Here a `mut` parameter has its last value.
            for (i, &at) in way.muts.iter().enumerate() {
                r.names[at].value = all.clone().part(i + 1)?;
                r.names[at].says = None;
            }
            let first = if way.muts.is_empty() { all } else { all.part(0)? };
            let value = if way.outcome.is_some() {
                let (there, value) = r.success(&first)?;
                returned = Some(there);
                value
            } else {
                first
            };
            // Each clause gives the result a name of its own.
            if !r.eat("_") {
                let result = r.ident()?;
                r.name(result, value)?;
            }
            r.need("=>")?;
            r.asks = true;
            let e = r.sometimes(Reader::whole)?.resolve(&BOOL)?;
            r.asks = false;
            r.need("}")?;
            r.names = names;
            let words = spelling(&r.ts[from..r.pos]);
            contract.push(ContractClause { kind: "ensures", index: ensures.len(), words: words.clone() });
            ensures.push(words);
            clauses.push(e.clone());
            post = Some(match post {
                Some(all) => all.binary("&&", e)?,
                None => e,
            });
        } else {
            break;
        }
    }
    let out = match out {
        Some(out) => out,
        None => r.slot(),
    };
    let mut open = pre.iter().collect::<Vec<_>>();
    while let Some(e) = open.pop() {
        match &e.kind {
            Kind::Binary(op, a, b) if op == "&&" => open.extend([&**a, &**b]),
            _ if e.quiet() => r.given.push(e.clone()),
            _ => {}
        }
    }
    if r.shared.open.len() == 1 {
        let offset = |at: usize| r.ts.get(at).map_or(text.len(), |t| t.as_ptr() as usize - text.as_ptr() as usize);
        // The condition of the only `requires`. Without one a new clause goes after the head, and after several it goes
        // after the last of them, as a clause of its own.
        r.shared.place = match conditions.as_slice() {
            [] => (offset(start), offset(start)),
            [(from, to)] => (offset(*from), offset(*to)),
            [.., (_, to)] => (offset(*to), offset(*to)),
        };
    } else {
        // The caller has to meet each part of each clause.
        for &(first, end) in &conditions {
            let (mut from, mut level) = (first, 0);
            for at in first..=end {
                let t = r.ts.get(at).copied().unwrap_or("");
                level += i32::from(matches!(t, "(" | "[")) - i32::from(matches!(t, ")" | "]"));
                if at == end || t == "&&" && level == 0 {
                    if let Some(part) = r.say(from, at) {
                        r.want(part);
                    }
                    from = at + 1;
                }
            }
        }
    }
    // A failure promises nothing.
    let kept = |e: Expr| match &returned {
        Some(there) => Expr { ty: BOOL, kind: Kind::Unary("!".into(), Box::new(there.clone())) }.binary("||", e),
        None => Ok(e),
    };
    let post = post.map(&kept).transpose()?;
    // The clauses one by one, where there are several, so that a counterexample can name the one that it breaks.
    let clauses = if clauses.len() > 1 { ensures.iter().cloned().zip(clauses.into_iter().map(&kept).collect::<Result<Vec<_>>>()?).collect() } else { vec![] };
    if pre.iter().chain(&post).any(Expr::every) {
        for clause in pre.iter().chain(&post) {
            // This refuses it where the condition would have to be false.
            clause.clone().each(&mut |_, _, _| Ok(Expr::truth(true)))?;
        }
        // It is proved for any element, apart from the code.
        if !r.shared.around.contains(name) {
            bail!(Around(name.to_owned()));
        }
        let note = format!(
            "{name}: Box assumes the clause about every element for those that the code reads. Who has to keep it proves it for an element at any index. That this covers all of them is a rule of Box"
        );
        r.shared.loops.insert((name.to_owned(), usize::MAX - 2), (note, BTreeMap::new()));
    }
    let ensures = ensures.join(" ");
    let meaning = r.shared.used.values().cloned().collect();
    r.ret = Some(way.clone());
    let looped_apart = pre.is_some() || post.is_some() || !way.muts.is_empty();
    let mut looped = r.ts[r.pos..].iter().any(|t| matches!(*t, "while" | "for" | "loop")) || r.shared.around.contains(name);
    let mut want = way.full.clone();
    if promise {
        let short = short.rsplit('.').next().unwrap_or(&short).to_owned();
        let body = Expr::truth(true);
        return Ok(Read {
            short,
            signature,
            params,
            slots,
            out,
            way,
            looped: true,
            exported,
            requires,
            contract,
            ensures,
            clauses,
            pre,
            post,
            body,
            meaning,
            wrote: writes(name).unwrap_or_default(),
        });
    }
    if looped {
        r.check = Some(Rc::new((out, None)));
        let kept = post.clone().map(|post| r.asked(name, post)).transpose()?;
        r.check = Some(Rc::new((out, kept)));
        want = BOOL;
        let known = writes(name);
        if known.is_some() || r.shared.open.len() > 1 {
            r.keeps = Some((slots.clone(), known.unwrap_or_default()));
        }
    }
    r.wrap = wrap;
    let body = match if every && !looped_apart { r.condition(&way)? } else { None } {
        Some(all) => {
            looped = false;
            all
        }
        None => r.region()?.resolve(&want)?,
    };
    ensure!(r.pos == r.ts.len(), "trailing tokens after {name}");
    if let Some((_, known)) = &r.keeps {
        let all = r.wrote.iter().filter(|(i, _)| way.muts.contains(i)).cloned().collect::<Parts>();
        if !all.iter().all(|(i, part)| known.iter().any(|(j, k)| i == j && part.starts_with(k))) {
            let all = known.iter().cloned().chain(all).collect::<Parts>();
            let all = way.muts.iter().flat_map(|&i| of_one(&all, i).into_iter().map(move |part| (i, part))).collect();
            WRITES.with_borrow_mut(|w| w.insert(name.to_owned(), all));
            bail!(Wider(name.to_owned()));
        }
        r.wrote = known.clone();
    }
    let whole = format!("{name}: {}", spelling(&r.ts[head..]));
    r.shared.used.insert(name.to_owned(), whole);
    let short = short.rsplit('.').next().unwrap_or(&short).to_owned();
    Ok(Read { short, signature, params, slots, out, way, looped, exported, requires, contract, ensures, clauses, pre, post, body, meaning, wrote: r.wrote })
}

/// Read a function, with every definition of the package that it refers to.
/// The error is `Needs` as long as `known` lacks one of them.
pub fn read(name: &str, text: &str, known: &Known) -> Result<Function> {
    WRITES.with_borrow_mut(BTreeMap::clear);
    let plain = attempt(name, text, known, Mode::default(), &BTreeSet::new(), None);
    if plain.as_ref().is_err_and(|e| !e.is::<Needs>()) {
        match apart(name, text, known) {
            Ok(f) => return Ok(f),
            Err(e) if e.is::<Needs>() => return Err(e),
            // The reason of the first attempt says more.
            Err(_) => {}
        }
    }
    Ok(plain?.0)
}

/// Read a function without the code of those that it calls at the calls. Their code is checked for any arguments instead,
/// so the proof stays small. But it fails if the code is safe only for these arguments, and no clause says so.
pub fn apart(name: &str, text: &str, known: &Known) -> Result<Function> {
    let f = guessed(name, text, known, true)?;
    ensure!(!f.loops.is_empty(), "nothing to take apart");
    Ok(f)
}

/// How many proofs the search for the invariants of one function may try. A count gives the same answer on every machine.
const TRIES: usize = 160;

/// Read a function, and find out what holds before each turn of its loops.
pub fn settle(name: &str, text: &str, known: &Known) -> Result<Function> {
    let whole = search(name, text, known);
    let sure = |f: &Function| crate::model::lower(f).is_ok_and(|m| crate::model::sure(&m) == Some(true));
    match whole {
        Err(e) if e.is::<Needs>() => Err(e),
        Ok(f) if sure(&f) => Ok(f),
        whole => match apart(name, text, known) {
            Ok(f) if whole.is_err() || sure(&f) => Ok(f),
            Err(e) if e.is::<Needs>() => Err(e),
            _ => whole,
        },
    }
}

pub fn search(name: &str, text: &str, known: &Known) -> Result<Function> {
    guessed(name, text, known, false)
}

/// First with the usual guesses, and with more of them only if those give no proof.
fn guessed(name: &str, text: &str, known: &Known, apart: bool) -> Result<Function> {
    crate::circuit::forget();
    WRITES.with_borrow_mut(BTreeMap::clear);
    let mode = Mode { apart, ..Mode::default() };
    let first = rounds(name, text, known, mode, 8)?.0;
    let sure = |f: &Function| crate::circuit::glance(|| crate::model::lower(f)).map(|m| crate::model::sure(&m) == Some(true));
    // One without a model gets none by a guess.
    let turns = first.loops.iter().any(|l| l.contains("before each turn"));
    if (!turns && !first.variable_divisor) || sure(&first).unwrap_or(true) {
        return Ok(first);
    }
    if first.variable_divisor
        && let Ok((tight, _)) = rounds(name, text, known, Mode { tight: true, ..mode }, 8)
        && crate::circuit::glance(|| crate::model::lower(&tight)).is_ok_and(|m| crate::model::proved(&m))
    {
        return Ok(tight);
    }
    if !turns {
        return Ok(first);
    }
    let second = rounds(name, text, known, Mode { more: true, ..mode }, 8)?.0;
    if sure(&second).unwrap_or(false) {
        return Ok(second);
    }
    // The quick search can miss even a fixed length when a wide subtraction guards a write.
    // Try those equalities together once, checking the whole function including every turn.
    if !first.lengths.is_empty()
        && let Ok((fixed, _)) = attempt(name, text, known, mode, &first.lengths, None)
        && crate::circuit::glance(|| crate::model::lower(&fixed)).is_ok_and(|m| crate::model::proved(&m))
    {
        return Ok(fixed);
    }
    // Check the pair with the ordinary budget for the whole claim. There
    // is no extra assumption about the midpoint or either update.
    if !second.intervals.is_empty()
        && let Ok((bounded, _)) = attempt(name, text, known, Mode { more: true, ..mode }, &second.intervals, None)
        && crate::circuit::glance(|| crate::model::lower(&bounded)).is_ok_and(|m| crate::model::proved(&m))
    {
        return Ok(bounded);
    }
    Ok(first)
}

/// How much work the loops of a called function may take. It is no part of the limit of the caller, so the order of the functions changes nothing.
const HINT: usize = 1_000_000;

/// The guesses that hold in this function without its callers.
fn hints(name: &str, known: &Known, most: usize) -> Result<BTreeSet<usize>> {
    let Some(Ok(text)) = known.get(name) else { return Ok(BTreeSet::new()) };
    let key = (name.to_owned(), text.clone());
    if let Some(found) = HINTS.with_borrow(|h| h.get(&key).cloned()) {
        return Ok(found);
    }
    // One that leads back here finds nothing yet.
    HINTS.with_borrow_mut(|h| h.insert(key.clone(), BTreeSet::new()));
    let find = |more| crate::circuit::limited(HINT, || rounds(name, text, known, Mode { apart: true, more, tight: false }, most)).0;
    let sure = |f: &Function| crate::circuit::glance(|| crate::model::lower(f)).is_ok_and(|m| crate::model::sure(&m) == Some(true));
    let found = match find(false) {
        Ok((f, _)) if !f.loops.is_empty() && !sure(&f) => find(true),
        other => other,
    };
    let found = match found {
        Ok((_, held)) => held,
        Err(e) if e.is::<Needs>() => {
            HINTS.with_borrow_mut(|h| h.remove(&key));
            return Err(e);
        }
        Err(_) => BTreeSet::new(),
    };
    HINTS.with_borrow_mut(|h| h.insert(key, found.clone()));
    Ok(found)
}

fn rounds(name: &str, text: &str, known: &Known, mode: Mode, most: usize) -> Result<(Function, BTreeSet<usize>)> {
    let (plain, mut active) = attempt(name, text, known, mode, &BTreeSet::new(), None)?;
    // Guesses only add to a model. So a function that has none yet gets none by them.
    if plain.loops.is_empty() || crate::circuit::glance(|| crate::model::lower(&plain)).map_or(true, |m| crate::model::sure(&m) == Some(true)) {
        return Ok((plain, BTreeSet::new()));
    }
    let mut good = BTreeSet::new();
    if most > 0 {
        for inner in &plain.inner {
            good.extend(hints(inner, known, most - 1)?.intersection(&active));
        }
        crate::circuit::forget();
    }
    // What a called function has shown on its own needs no other search when its code is checked for any arguments.
    let settled: BTreeSet<usize> = if mode.apart { plain.inner.iter().map(|n| owner(n)).collect() } else { BTreeSet::new() };
    active.retain(|g| good.contains(g) || !settled.contains(&(g >> 17)));
    if !good.is_empty() {
        let f = attempt(name, text, known, mode, &good, None)?.0;
        if crate::circuit::glance(|| crate::model::lower(&f)).is_ok_and(|m| crate::model::sure(&m) == Some(true)) {
            return Ok((f, good));
        }
    }
    // Start with no guess, and add each one that holds with those before it. That keeps the proofs small.
    loop {
        let before = good.len();
        for &guess in &active {
            if good.contains(&guess) {
                continue;
            }
            let mut with = good.clone();
            with.insert(guess);
            let f = attempt(name, text, known, mode, &with, Some(guess))?.0;
            if crate::circuit::hunch(|| crate::model::lower(&f)).is_ok_and(|m| crate::model::proved(&m)) {
                good = with;
            }
        }
        if good.len() == before {
            break;
        }
    }
    let f = attempt(name, text, known, mode, &good, None)?.0;
    if crate::circuit::glance(|| crate::model::lower(&f)).is_ok_and(|m| crate::model::sure(&m) == Some(true)) {
        return Ok((f, good));
    }
    // Some guesses hold only together. Drop each guess that fails, until all that are left support one another.
    let mut tries = 0;
    loop {
        let (mut kept, mut unsure) = (BTreeSet::new(), BTreeSet::new());
        for &guess in &active {
            tries += 1;
            if tries > TRIES {
                return Ok((plain, BTreeSet::new()));
            }
            match crate::model::holds(&attempt(name, text, known, mode, &active, Some(guess))?.0) {
                Some(true) => drop(kept.insert(guess)),
                Some(false) => {}
                None => drop(unsure.insert(guess)),
            }
        }
        if kept.len() == active.len() {
            break;
        }
        // A proof that was too large can get smaller without the wrong guesses.
        if kept.len() + unsure.len() < active.len() {
            kept.extend(unsure);
        }
        active = kept;
    }
    let f = attempt(name, text, known, mode, &active, None)?.0;
    Ok((f, active))
}

/// How to read a function: apart from the code that it calls, and with more guesses.
#[derive(Clone, Copy, Default)]
struct Mode {
    apart: bool,
    more: bool,
    tight: bool,
}

/// Read a function with these guesses about its loops. Also give every guess there is.
fn attempt(name: &str, text: &str, known: &Known, mode: Mode, active: &BTreeSet<usize>, only: Option<usize>) -> Result<(Function, BTreeSet<usize>)> {
    let (mut around, mut again) = (BTreeSet::new(), BTreeSet::new());
    if mode.apart {
        around.insert(name.to_owned());
    }
    loop {
        match with(name, text, known, active, only, (&around, &again), mode) {
            Err(e) if e.is::<Again>() => {
                let Again(name) = e.downcast()?;
                around.insert(name.clone());
                ensure!(again.insert(name.clone()), "{name} calls itself");
            }
            // Each such reading adds a part, and there are only so many.
            Err(e) if e.is::<Wider>() => {}
            Err(e) if e.is::<Around>() => {
                let Around(name) = e.downcast()?;
                ensure!(around.insert(name.clone()), "{name} needs another form");
            }
            other => return other,
        }
    }
}

fn with(
    name: &str,
    text: &str,
    known: &Known,
    active: &BTreeSet<usize>,
    only: Option<usize>,
    (around, again): (&BTreeSet<String>, &BTreeSet<String>),
    mode: Mode,
) -> Result<(Function, BTreeSet<usize>)> {
    let mut shared = Shared {
        known,
        open: vec![name.to_owned()],
        types: BTreeMap::new(),
        used: BTreeMap::new(),
        edges: BTreeSet::new(),
        services: BTreeSet::new(),
        replies: BTreeMap::new(),
        obliged: false,
        filled: false,
        depth: 0,
        slots: 0,
        steps: 0,
        fresh: vec![],
        loops: BTreeMap::new(),
        active: active.clone(),
        only,
        wants: vec![],
        place: (0, 0),
        around: around.clone(),
        again: again.clone(),
        promise: false,
        every: false,
        apart: mode.apart,
        more: mode.more,
        lengths: BTreeSet::new(),
        intervals: BTreeSet::new(),
        variable_divisor: false,
        tight: mode.tight,
    };
    let Read {
        short, signature, mut params, mut slots, mut out, way, exported, requires, contract, ensures, mut clauses, pre, mut post, body, meaning, ..
    } = definition(&mut shared, name, text)?;
    let mut args = params.iter().filter_map(|(name, ty)| if let Ty::Word(w) = ty { Some((name.clone(), *w)) } else { None }).collect::<Vec<_>>();
    let mut ret = if let Ty::Word(w) = way.full { w } else { 0 };
    let Shared { edges, obliged, filled, fresh, loops, slots: next, wants, place, .. } = shared;
    let wants = merged(wants);
    let inner = loops.iter().filter(|((of, at), _)| *at < usize::MAX - 2 && of != name).map(|((of, _), _)| of.clone()).collect::<BTreeSet<_>>();
    let guesses = loops.values().flat_map(|(_, g)| g.keys().copied()).collect();
    let loops = loops
        .into_iter()
        .map(|((_, at), (header, guesses))| {
            if at >= usize::MAX - 2 {
                return header;
            }
            let held = guesses.into_iter().filter(|(id, _)| active.contains(id)).map(|(_, text)| text).collect::<Vec<_>>();
            let held = if held.is_empty() { "nothing about its state".into() } else { held.join(", ") };
            format!("{header}: before each turn it assumes {held}. Checked at the start and after a turn; that it then holds for every turn is a rule of Box")
        })
        .collect::<Vec<_>>();
    if !loops.is_empty() {
        (out, ret, args) = (next, 1, vec![]);
        // While one guess is tried, the clause is no question.
        post = post.filter(|_| only.is_none()).map(|_| Expr::var(out, BOOL));
        // With a loop the body gives the truth of all the clauses together.
        clauses.clear();
        for (name, slot, ty) in fresh {
            params.push((name, ty));
            slots.push(slot);
        }
    }
    let last = way.muts.iter().map(|&i| params[i].0.clone()).collect();
    let f = Function {
        lengths: shared.lengths,
        intervals: shared.intervals,
        variable_divisor: shared.variable_divisor,
        name: short,
        signature,
        params,
        out,
        args,
        ret,
        exported,
        requires,
        contract,
        ensures,
        clauses,
        pre,
        post,
        body,
        meaning,
        edges,
        services: shared.services,
        replies: shared.replies,
        obliged,
        filled,
        last,
        slots,
        loops,
        wants,
        place,
        inner,
    };
    Ok((f, guesses))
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
        run(&f.body, &mut args.iter().copied().enumerate().collect())
    }

    #[test]
    fn no_assumptions_about_skipped_code() {
        let base = "namespace test; pub fn f(x: u64) -> u64";
        for s in [
            "{ x } trailing",
            "{ x + 1 } { x }",
            "{ x.abs() }",
            "{ f(x) }",
            "{ g(x) }",
            "{ x + LIMIT }",
            "{ x + 1u32 }",
            "{ if true { x } else { bad() } }",
            "{ let y = 1 x + y }",
            "ensures { y => y } { x }",
            "{ x /* z */ }",
            "{ return x x }",
            "{ if x > 1 { return x } }",
            "{ if x > 1 { x } x }",
            "{ let y = if x > 1 { return x } else { 2 } y }",
            "{ y = 1 x }",
            "{ let y = x y = 1u32 y }",
            "{ let y = 0 while x > 1 { y += 1 } x }",
            "{ let y = x if y is .Var { return 1 } y }",
        ] {
            assert!(parse("test.f", &format!("{base} {s}")).is_err(), "{s}");
        }
        assert!(parse("test.g", &format!("{base} {{ x }}")).is_err());
        assert!(parse("other.f", &format!("{base} {{ x }}")).is_err());
        assert!(parse("test.f", "namespace test; @overflow(trap) fn f(x:u64)->u64{x+1}").is_err());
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
        for literal in [r#"b"""#, r#"b"é""#, r#"b"\n""#, r#"b"$x""#, r#"x"hi""#] {
            assert!(tokens(literal).is_err(), "{literal}");
        }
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
        assert!(read("fn f(x: u32) -> u32 { again(x) }").unwrap().loops[0].contains("ns.again calls itself"));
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
        assert!(!read("fn f(secret: u32) -> u32 { back(secret) }").unwrap().plain());
    }
}
