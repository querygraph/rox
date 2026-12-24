//! Rules that an author writes in comments, which rustc ignores.
//!
//! ```text
//!     //@ requires index < items.len()    (above an unsafe function)
//!     //@ panics only when high < low
//!     //@ ensures result <= 100
//!     //@ invariant low <= high            (above a loop)
//!     //@ decreases high - low             (above a loop, to prove that it ends)
//! ```
//!
//! An expression looks like Rust, but its numbers are exact, so nothing in it overflows. We translate it into
//! AnTT by its types, and refuse what we can't translate exactly.

use crate::source::{Function, Loop, Token, closing, get, loops, put, string, text, tokens};
use regex::Regex;
use serde_json::{Value as Json, json};
use sha2::{Digest, Sha256};
use std::sync::LazyLock;

/// Why Rox can't read a rule.
#[derive(Clone, Debug, PartialEq)]
pub struct Unreadable(pub String);

type Read<T> = Result<T, Unreadable>;

fn refuse<T>(why: impl Into<String>) -> Read<T> {
    Err(Unreadable(why.into()))
}

/// Names and what each has, in the order in which they came.
pub type Fields = Vec<(String, String)>;
pub type Structs = Vec<(String, Fields)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// What each caller of an unsafe function has to see to.
    Requires,
    Panics,
    Ensures,
    Invariant,
    Decreases,
}

impl Kind {
    pub const ALL: [Kind; 5] = [Kind::Requires, Kind::Panics, Kind::Ensures, Kind::Invariant, Kind::Decreases];
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub kind: Kind,
    /// As the author wrote it.
    pub text: String,
    pub line: usize,
    /// In AnTT.
    pub clause: String,
    /// In Rust, for an `ensures`, to test it on a call that has returned. Its helpers are in `examples/tape.rs`.
    pub test: String,
    pub of_loop: String,
}

#[derive(Clone, Debug)]
struct Value {
    /// Nothing for a prop.
    text: String,
    /// In Rust: an `i128`, a `bool`, or where a value of another type stands. It gives up with `?` where it can't tell.
    run: String,
    /// nat, int, prop, literal, or a Rust type
    of: String,
    /// What has to hold for each index in it to be in range.
    in_range: Vec<String>,
    prop: Option<Prop>,
}

fn value(text: impl Into<String>, of: &str) -> Value {
    Value { text: text.into(), run: String::new(), of: of.to_string(), in_range: vec![], prop: None }
}

impl Value {
    fn run(self, run: String) -> Value {
        Value { run, ..self }
    }
}

fn claim(prop: Prop) -> Value {
    Value { prop: Some(prop), ..value("", "prop") }
}

/// A condition, before it is written in AnTT.
#[derive(Clone, Debug)]
enum Prop {
    /// Its text, what has to be in range, and a `bool` in Rust.
    Is(String, Vec<String>, String),
    Not(Box<Prop>),
    /// Its sign is `×`, `⊎`, `→` or `↔`.
    Join(Box<Prop>, &'static str, Box<Prop>),
    /// For all numbers with this name, if the sign is `→`, and for some, if it is `×`.
    Each(String, &'static str, Box<Prop>),
}

impl Prop {
    fn join(self, sign: &'static str, right: Prop) -> Prop {
        Prop::Join(Box::new(self), sign, Box::new(right))
    }

    /// In AnTT. An element past the end has no value in Rust, and some value in AnTT. So a comparison with one counts as false where that makes
    /// the rule say more, and as true elsewhere. Then no rule is proved because of such an element. `known` is what the rest of the rule has said already.
    fn written(&self, says_more_if_false: bool, known: &[String]) -> Read<String> {
        Ok(match self {
            Prop::Is(text, in_range, _) => {
                let sign = if says_more_if_false { "×" } else { "→" };
                in_range.iter().rev().filter(|each| !known.contains(each)).fold(text.clone(), |text, each| format!("({each} {sign} {text})"))
            }
            Prop::Not(inner) => format!("(¬ {})", inner.written(!says_more_if_false, known)?),
            Prop::Join(left, sign, right) => {
                let ways = |side: &Prop| Ok((side.written(true, known)?, side.written(false, known)?));
                if *sign == "↔" {
                    let ((left, other_left), (right, other_right)) = (ways(left)?, ways(right)?);
                    if left != other_left || right != other_right {
                        return refuse("Rox can't compare two conditions that read elements. Say it with `==>`");
                    }
                    return Ok(format!("({left} ↔ {right})"));
                }
                let of_left = says_more_if_false != (*sign == "→");
                let more = if *sign == "⊎" { vec![] } else { left.facts(of_left, known) };
                let of_left = left.written(of_left, known)?;
                format!("({of_left} {sign} {})", right.written(says_more_if_false, &[known, &more].concat())?)
            }
            Prop::Each(name, sign, inner) => format!("(({name} : ℕ) {sign} {})", inner.written(says_more_if_false, known)?),
        })
    }

    /// In Rust: whether it holds, or `None` where that can't be told, as with an element past the end.
    fn run(&self) -> String {
        const AT: &str = "crate::rox_tape";
        match self {
            Prop::Is(.., run) => format!("(|| -> {AT}::Sure {{ {AT}::Sure::Some({run}) }})()"),
            Prop::Not(inner) => format!("{AT}::not({})", inner.run()),
            Prop::Join(left, sign, right) => {
                let name = match *sign {
                    "×" => "and",
                    "⊎" => "or",
                    "→" => "implies",
                    _ => "same",
                };
                format!("{AT}::{name}({}, {})", left.run(), right.run())
            }
            Prop::Each(name, sign, inner) => {
                let is_for_all = *sign == "→";
                format!("{AT}::each({is_for_all}, &|{}: i128| {})", name.replace('-', "_"), inner.run())
            }
        }
    }

    /// What surely holds if it does, once it is written like that.
    fn facts(&self, says_more_if_false: bool, known: &[String]) -> Vec<String> {
        match self {
            Prop::Is(text, in_range, _) if says_more_if_false || in_range.iter().all(|each| known.contains(each)) => {
                [std::slice::from_ref(text), in_range.as_slice()].concat()
            }
            Prop::Join(left, "×", right) => [left.facts(says_more_if_false, known), right.facts(says_more_if_false, known)].concat(),
            _ => vec![],
        }
    }
}

/// The type of the elements of a slice, an array or a `Vec`.
fn element(of: &str) -> Option<&str> {
    if let Some(inner) = of.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
        return Some(inner.rsplit_once(';').map_or(inner, |(inner, _)| inner).trim());
    }
    Some(of.strip_prefix("Vec")?.trim_start().strip_prefix('<')?.strip_suffix('>')?.trim())
}

/// What a name means in a rule.
struct Scope<'a> {
    kind: Kind,
    parameters: Fields,
    returns: String,
    structs: &'a Structs,
    locals: Fields,
}

pub fn unsigned(name: &str) -> Option<u32> {
    [("u8", 8), ("u16", 16), ("u32", 32), ("u64", 64), ("u128", 128), ("usize", 64)].into_iter().find(|(n, _)| *n == name).map(|(_, bits)| bits)
}

pub fn signed(name: &str) -> Option<u32> {
    [("i8", 8), ("i16", 16), ("i32", 32), ("i64", 64), ("i128", 128), ("isize", 64)].into_iter().find(|(n, _)| *n == name).map(|(_, bits)| bits)
}

/// The fields of each struct that has names for them.
pub fn structs<'a>(files: impl IntoIterator<Item = &'a [char]>) -> Structs {
    let mut found: Structs = vec![];
    for text in files {
        let items = tokens(text);
        for i in 0..items.len() {
            if !(items[i].is("struct") && items[i].is_word()) {
                continue;
            }
            let Some(j) = (i + 2..items.len()).find(|&j| items[j].is_in(&["{", ";", "("])).filter(|&j| items[j].is("{")) else { continue };
            let name = &items[i + 1].text;
            // Two structs of one name would make a field's type a guess.
            let fields = if get(&found, name).is_some() { vec![] } else { named(&items[j + 1..closing(&items, j).max(j + 1)]) };
            put(&mut found, name, fields);
        }
    }
    found
}

/// The names and types in `a: T, b: U`, with any attributes and `pub` left out.
fn named(items: &[Token]) -> Fields {
    let (mut parts, mut depth, mut i): (Vec<Vec<&str>>, i32, usize) = (vec![vec![]], 0, 0);
    while i < items.len() {
        let item = &items[i];
        if item.is("#") && depth == 0 {
            i = closing(items, i + 1) + 1;
            continue;
        }
        depth += i32::from(item.is_in(&["(", "[", "{", "<"])) - i32::from(item.is_in(&[")", "]", "}", ">"]));
        if item.is(",") && depth == 0 {
            parts.push(vec![]);
        } else if let Some(part) = parts.last_mut() {
            part.push(&item.text);
        }
        i += 1;
    }
    let mut found = vec![];
    for words in parts {
        if let Some(at) = words.iter().position(|w| *w == ":").filter(|&at| at > 0) {
            put(&mut found, words[at - 1], type_of(&words[at + 1..]));
        }
    }
    found
}

/// A type's words, without lifetimes, as `&mut Vec < u32 >`.
fn type_of(words: &[&str]) -> String {
    let words: Vec<&str> = words.iter().filter(|w| !w.starts_with('\'')).flat_map(|w| w.split_whitespace()).collect();
    words.join(" ").replace("& mut ", "&mut ").replace("& ", "&")
}

/// The types of a function's parameters, by name, and of what it returns.
pub fn signature(text: &[char], function: &Function) -> (Fields, String) {
    static SELF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bSelf\b").unwrap());
    let items: Vec<Token> = tokens(text).into_iter().filter(|t| function.start <= t.start && t.start < function.body).collect();
    let mut at = items.iter().position(|t| t.is("fn")).map_or(items.len(), |i| i + 2);
    if items.get(at).is_some_and(|t| t.is("<")) {
        let mut depth = 0;
        while at < items.len() {
            depth += i32::from(items[at].is("<")) - i32::from(items[at].is(">"));
            at += 1;
            if depth == 0 {
                break;
            }
        }
    }
    if at >= items.len() {
        return (vec![], "()".to_string());
    }
    let end = closing(&items, at);
    let inside = items.get(at + 1..end).unwrap_or_default();
    let mut parameters = named(inside);
    let receiver: String = inside.iter().filter(|t| t.kind != crate::source::Kind::Lifetime).map(|t| t.text.as_str()).collect();
    match receiver.split(',').next().unwrap_or_default() {
        "self" | "mutself" => put(&mut parameters, "self", function.owner.clone()),
        "&self" => put(&mut parameters, "self", format!("&{}", function.owner)),
        "&mutself" => put(&mut parameters, "self", format!("&mut {}", function.owner)),
        _ => {}
    }
    let rest: Vec<&str> = items.get(end + 1..).unwrap_or_default().iter().map(|t| t.text.as_str()).collect();
    let returns = if rest.first() == Some(&"->") { type_of(&rest[1..rest.iter().position(|w| *w == "where").unwrap_or(rest.len())]) } else { "()".to_string() };
    let own = |of: &str| SELF.replace_all(of, regex::NoExpand(&function.owner)).into_owned();
    (parameters.iter().map(|(name, of)| (name.clone(), own(of))).collect(), own(&returns))
}

/// The types that the body states for its variables.
fn locals(whole: &[char], function: &Function) -> Fields {
    static LET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\blet\s+(?:mut\s+)?(\w+)\s*:\s*([^=;]+)[=;]").unwrap());
    let mut found = vec![];
    for part in LET.captures_iter(&string(&whole[function.body..function.end])) {
        let items = tokens(&text(&part[2]));
        put(&mut found, &part[1], type_of(&items.iter().map(|t| t.text.as_str()).collect::<Vec<_>>()));
    }
    found
}

/// The text after `//@` on a line that has only that, or None.
fn comment(line: &[char]) -> Option<String> {
    let line = string(line);
    let blank = |c| c == ' ' || c == '\t';
    let body = line.trim_start_matches(blank).strip_prefix("//@")?;
    Some(body.trim_start_matches(blank).trim_end_matches([' ', '\t', '\r']).to_string())
}

/// What follows these words, each with space after it.
fn after<'a>(body: &'a str, words: &[&str]) -> Option<&'a str> {
    let mut rest = body;
    for word in words {
        let next = rest.strip_prefix(word)?;
        rest = next.trim_start();
        if rest.len() == next.len() {
            return None;
        }
    }
    Some(rest).filter(|r| !r.is_empty())
}

/// The rules of each function in a file, and the comments that Rox can't read, as (line, message).
pub fn read(text: &[char], found: &[Function], fields: &Structs) -> (Vec<Vec<Rule>>, Vec<(usize, String)>) {
    let (mut rules, mut wrong) = (vec![vec![]; found.len()], vec![]);
    let code = tokens(text);
    let mut start = 0;
    for (i, line) in text.split(|&c| c == '\n').enumerate() {
        let (from, end) = (start, start + line.len());
        start = end + 1;
        let Some(body) = comment(line) else { continue };
        if code.iter().any(|t| t.start <= from && from < t.end) {
            continue; // inside a string
        }
        match read_one(text, &body, next(&code, end), found, fields) {
            Ok((of, kind, clause, test, of_loop)) => rules[of].push(Rule { kind, text: body, line: i + 1, clause, test, of_loop }),
            Err(Unreadable(why)) => wrong.push((i + 1, why)),
        }
    }
    (rules, wrong)
}

/// The function that a rule is about, by its index, with the rule's kind, its clause, its test and its loop.
fn read_one(text: &[char], body: &str, following: Option<usize>, found: &[Function], fields: &Structs) -> Read<(usize, Kind, String, String, String)> {
    let one = |kind, words: &[&str]| after(body, words).map(|rest| (kind, rest));
    let above_function =
        one(Kind::Panics, &["panics", "only", "when"]).or_else(|| one(Kind::Ensures, &["ensures"])).or_else(|| one(Kind::Requires, &["requires"]));
    if let Some((kind, expression)) = above_function {
        let Some(of) = found.iter().position(|f| Some(f.start) == following) else { return refuse("there is no function right below this rule") };
        let function = &found[of];
        if function.rattle.is_empty() && !function.owner.is_empty() {
            return refuse("Rattle takes no rule on a trait's method");
        }
        if kind == Kind::Requires && !is_unsafe(text, function) {
            return refuse(
                "`requires` is for an `unsafe fn`. Safe code may call any other function with any value, so say when it panics, with `panics only when`",
            );
        }
        let (parameters, returns) = signature(text, function);
        let scope = Scope { kind, parameters, returns, structs: fields, locals: vec![] };
        let test = if kind == Kind::Ensures { parse(expression, &scope, |value| Ok(prop(value)?.run()))? } else { String::new() };
        return Ok((of, kind, proposition(expression, &scope)?, test, String::new()));
    }
    let Some((kind, expression)) = one(Kind::Invariant, &["invariant"]).or_else(|| one(Kind::Decreases, &["decreases"])) else {
        return refuse("a rule starts with `requires`, `panics only when`, `ensures`, `invariant` or `decreases`");
    };
    let below = found.iter().enumerate().find_map(|(of, f)| loops(text, f).into_iter().find(|l| Some(l.start) == following).map(|l| (of, l)));
    let Some((of, a_loop)) = below else { return refuse("there is no loop right below this rule") };
    if a_loop.name.is_empty() {
        return refuse("give this loop a label, as in `'search: loop`, so that Rox can name it");
    }
    if found[of].rattle.is_empty() {
        return refuse("Rox can't name this function for Rattle");
    }
    let scope = inside(text, &found[of], kind, fields);
    let clause = if kind == Kind::Invariant { proposition(expression, &scope)? } else { measure(expression, &scope)? };
    Ok((of, kind, clause, String::new(), a_loop.name))
}

/// Whether a function is an `unsafe fn`.
fn is_unsafe(text: &[char], function: &Function) -> bool {
    tokens(&text[function.start..function.name_at]).iter().any(|t| t.is("unsafe"))
}

fn inside<'a>(text: &[char], function: &Function, kind: Kind, structs: &'a Structs) -> Scope<'a> {
    let (parameters, returns) = signature(text, function);
    Scope { kind, parameters, returns, structs, locals: locals(text, function) }
}

/// What a person reads before relying on a function's rules, or None if it has none that a caller sees.
///
/// It has the signature, the rules and the fields of each struct that they lead to. The digest changes if any does.
pub fn promise(whole: &[char], function: &Function, rules: &[Rule], fields: &Structs) -> Option<Json> {
    let seen: Vec<&str> = rules.iter().filter(|r| matches!(r.kind, Kind::Requires | Kind::Panics | Kind::Ensures)).map(|r| r.text.as_str()).collect();
    if seen.is_empty() {
        return None;
    }
    let items = tokens(whole);
    let words: Vec<String> = items.into_iter().filter(|t| function.start <= t.start && t.start < function.body).map(|t| t.text).collect();
    let mut types = std::collections::BTreeMap::<String, Json>::new();
    let signature = words.join(" ");
    let mut waiting = [vec![function.owner.clone()], words].concat();
    while let Some(name) = waiting.pop() {
        if let Some(given) = get(fields, &name).filter(|_| !types.contains_key(&name)) {
            types.insert(name, given.iter().map(|(n, of)| (n.clone(), json!(of))).collect::<serde_json::Map<_, _>>().into());
            waiting.extend(given.iter().flat_map(|(_, of)| tokens(&text(of))).map(|t| t.text));
        }
    }
    let types: serde_json::Map<String, Json> = types.into_iter().collect();
    let mut found = json!({"function": function.name, "signature": signature, "rules": seen, "types": types});
    found["digest"] = json!(sha256(canonical(&found).as_bytes()));
    Some(found)
}

pub fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// JSON with sorted keys, a space after `,` and `:`, and only ASCII. The digests that people approved are of this form.
pub fn canonical(value: &Json) -> String {
    match value {
        Json::Object(map) => {
            let mut entries: Vec<_> = map.iter().collect();
            entries.sort_by_key(|(key, _)| key.as_str());
            let entries: Vec<String> = entries.iter().map(|(key, v)| format!("{}: {}", canonical(&json!(key)), canonical(v))).collect();
            format!("{{{}}}", entries.join(", "))
        }
        Json::Array(items) => format!("[{}]", items.iter().map(canonical).collect::<Vec<_>>().join(", ")),
        Json::String(text) => {
            let mut made = String::from('"');
            for unit in text.encode_utf16() {
                match unit {
                    0x22 => made.push_str("\\\""),
                    0x5c => made.push_str("\\\\"),
                    0x0a => made.push_str("\\n"),
                    0x0d => made.push_str("\\r"),
                    0x09 => made.push_str("\\t"),
                    0x08 => made.push_str("\\b"),
                    0x0c => made.push_str("\\f"),
                    0x20..=0x7f => made.push(char::from(unit as u8)),
                    _ => made.push_str(&format!("\\u{unit:04x}")),
                }
            }
            made + "\""
        }
        other => other.to_string(),
    }
}

/// The offset of the first code after `at` that isn't an attribute.
fn next(code: &[Token], at: usize) -> Option<usize> {
    let mut i = code.iter().position(|t| t.start >= at)?;
    while i + 1 < code.len() && code[i].is("#") {
        i = closing(code, i + 1) + 1;
    }
    code.get(i).map(|t| t.start)
}

/// A number that falls on each turn of a loop, in AnTT. Its subtraction stops at zero.
fn measure(text: &str, scope: &Scope) -> Read<String> {
    parse(text, scope, measured)
}

/// A rule's expression, in AnTT.
fn proposition(text: &str, scope: &Scope) -> Read<String> {
    parse(text, scope, condition)
}

/// What falls on each turn, going by a `while`'s condition, or None. Rattle has to prove it, so a bad guess claims nothing.
pub fn likely_measure(a_loop: &Loop, text: &[char], function: &Function, fields: &Structs) -> Option<String> {
    static PART: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*([^<>=!|]+?)\s*(<=|>=|<|>|!=)\s*([^<>=!|]+?)\s*\z").unwrap());
    let scope = inside(text, function, Kind::Decreases, fields);
    a_loop.condition.split("&&").find_map(|part| {
        let part = PART.captures(part)?;
        let (left, right) = (&part[1], &part[3]);
        let guess = match &part[2] {
            "<" => format!("{right} - {left}"),
            "<=" => format!("{right} + 1 - {left}"),
            ">" => format!("{left} - {right}"),
            ">=" => format!("{left} + 1 - {right}"),
            _ => left.to_string(),
        };
        measure(&guess, &scope).ok()
    })
}

fn parse(text: &str, scope: &Scope, as_kind: fn(&Value) -> Read<String>) -> Read<String> {
    static WORDS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\s*(?:(\d[\d_]*)(?:[ui](?:8|16|32|64|128|size))?\b|(\w+)|(==>|==|!=|<=|>=|&&|\|\||::|[-+*/%<>!().,|\[\]]))").unwrap());
    let (mut items, mut rest) = (vec![], text);
    while !rest.trim().is_empty() {
        let Some(found) = WORDS.captures(rest) else { return refuse(format!("Rox can't read `{}`", rest.trim())) };
        items.push(match found.get(1) {
            Some(number) => number.as_str().replace('_', ""),
            None => found.get(2).or(found.get(3)).map_or("", |m| m.as_str()).to_string(),
        });
        rest = &rest[found[0].len()..];
    }
    let mut reader = Reader { items: items.into(), scope, each: vec![] };
    let value = reader.implication()?;
    let made = as_kind(&value)?;
    match reader.items.front() {
        Some(item) => refuse(format!("Rox doesn't expect `{item}` there")),
        None => Ok(made),
    }
}

const COMPARISONS: [&str; 6] = ["==", "!=", "<", "<=", ">", ">="];

struct Reader<'a> {
    items: std::collections::VecDeque<String>,
    scope: &'a Scope<'a>,
    /// The names that a `forall` or an `exists` around this place gives.
    each: Vec<String>,
}

fn z(value: &Value) -> &'static str {
    if value.of == "int" { "ℤ" } else { "" }
}

impl Reader<'_> {
    fn take(&mut self, wanted: &[&str]) -> Option<String> {
        self.items.pop_front_if(|item| wanted.contains(&item.as_str()))
    }

    fn expect(&mut self, wanted: &str) -> Read<()> {
        self.take(&[wanted]).map(|_| ()).ok_or_else(|| Unreadable(format!("`{wanted}` is missing")))
    }

    fn word(&mut self) -> String {
        self.items.pop_front().unwrap_or_default()
    }

    /// `|i, j|` and a condition on them, which goes on as far as it can.
    fn for_each(&mut self, sign: &'static str) -> Read<Value> {
        self.expect("|")?;
        let mut names = vec![];
        loop {
            let name = self.word();
            if !name.starts_with(|c: char| c.is_alphabetic() || c == '_') {
                return refuse("name what this is about, as in `forall|i| i < v.len() ==> v[i] > 0`");
            }
            names.push(name);
            if self.take(&[","]).is_none() {
                break;
            }
        }
        self.expect("|")?;
        let around = self.each.len();
        self.each.extend(names.iter().cloned());
        let inner = self.implication()?;
        self.each.truncate(around);
        Ok(claim(names.iter().rev().fold(prop(&inner)?, |inner, name| Prop::Each(each(name), sign, Box::new(inner)))))
    }

    fn joined(&self, left: &Value, sign: &'static str, right: &Value) -> Read<Value> {
        Ok(claim(prop(left)?.join(sign, prop(right)?)))
    }

    fn implication(&mut self) -> Read<Value> {
        let left = self.either()?;
        if self.take(&["==>"]).is_none() {
            return Ok(left);
        }
        prop(&left)?;
        let right = self.implication()?;
        self.joined(&left, "→", &right)
    }

    fn either(&mut self) -> Read<Value> {
        let mut left = self.both()?;
        while self.take(&["||"]).is_some() {
            prop(&left)?;
            let right = self.both()?;
            left = self.joined(&left, "⊎", &right)?;
        }
        Ok(left)
    }

    fn both(&mut self) -> Read<Value> {
        let mut left = self.comparison()?;
        while self.take(&["&&"]).is_some() {
            prop(&left)?;
            let right = self.comparison()?;
            left = self.joined(&left, "×", &right)?;
        }
        Ok(left)
    }

    fn comparison(&mut self) -> Read<Value> {
        let left = self.sum()?;
        let Some(sign) = self.take(&COMPARISONS) else { return Ok(left) };
        let right = self.sum()?;
        if self.items.front().is_some_and(|item| COMPARISONS.contains(&item.as_str())) {
            return refuse("join two comparisons with `&&`");
        }
        let logical = |v: &Value| v.of == "prop" || v.of == "bool";
        if logical(&left) && logical(&right) && (sign == "==" || sign == "!=") {
            let same = self.joined(&left, "↔", &right)?;
            return Ok(if sign == "==" { same } else { claim(Prop::Not(Box::new(prop(&same)?))) });
        }
        let in_range = [left.in_range.clone(), right.in_range.clone()].concat();
        let (left, right) = numbers(left, right)?;
        let text = match sign.as_str() {
            "==" => format!("({} ≡ {})", left.text, right.text),
            "!=" => format!("({} ≢ {})", left.text, right.text),
            "<" => format!("({} <{} {})", left.text, z(&left), right.text),
            "<=" => format!("({} ≤{} {})", left.text, z(&left), right.text),
            ">" => format!("({} <{} {})", right.text, z(&left), left.text),
            _ => format!("({} ≤{} {})", right.text, z(&left), left.text),
        };
        Ok(claim(Prop::Is(text, in_range, format!("{} {sign} {}", left.run, right.run))))
    }

    fn sum(&mut self) -> Read<Value> {
        let mut left = self.product()?;
        while let Some(sign) = self.take(&["+", "-"]) {
            let (l, right) = numbers(left, self.product()?)?;
            if sign == "-" && l.of != "int" && self.scope.kind != Kind::Decreases {
                return refuse("an unsigned subtraction could go below zero, so move that part to the other side as an addition");
            }
            let run = format!("{}.checked_{}({})?", l.run, if sign == "+" { "add" } else { "sub" }, right.run);
            left = Value {
                in_range: [l.in_range.clone(), right.in_range].concat(),
                ..value(format!("({} {sign}{} {})", l.text, z(&l), right.text), &l.of).run(run)
            };
        }
        Ok(left)
    }

    fn product(&mut self) -> Read<Value> {
        let mut left = self.unary()?;
        while let Some(sign) = self.take(&["*", "/", "%"]) {
            let right = self.unary()?;
            if sign == "*" {
                let (l, right) = numbers(left, right)?;
                let run = format!("{}.checked_mul({})?", l.run, right.run);
                left = Value {
                    in_range: [l.in_range.clone(), right.in_range].concat(),
                    ..value(format!("({} *{} {})", l.text, z(&l), right.text), &l.of).run(run)
                };
            } else if (left.of == "nat" || left.of == "literal") && right.of == "literal" && right.text.chars().any(|c| c != '0') {
                let run = format!("{}.checked_{}({})?", left.run, if sign == "/" { "div" } else { "rem" }, right.run);
                left = Value { in_range: left.in_range, ..value(format!("({} {sign} {})", left.text, right.text), "nat").run(run) };
            } else {
                return refuse("Rox can only divide an unsigned number by a number that you write out");
            }
        }
        Ok(left)
    }

    fn unary(&mut self) -> Read<Value> {
        if self.take(&["!"]).is_some() {
            let inner = self.unary()?;
            return Ok(claim(Prop::Not(Box::new(prop(&inner)?))));
        }
        if self.take(&["-"]).is_some() {
            let inner = self.unary()?;
            let run = format!("0i128.checked_sub({})?", inner.run);
            return match inner.of.as_str() {
                "int" => Ok(Value { in_range: inner.in_range, ..value(format!("((pos 0) -ℤ {})", inner.text), "int").run(run) }),
                "literal" => Ok(value(format!("((pos 0) -ℤ (pos {}))", inner.text), "int").run(run)),
                _ => refuse("an unsigned number has no negative"),
            };
        }
        self.path()
    }

    fn path(&mut self) -> Read<Value> {
        let mut found = if self.take(&["("]).is_some() {
            let inner = self.implication()?;
            self.expect(")")?;
            inner
        } else if self.items.is_empty() {
            return refuse("the rule ends too early");
        } else {
            let word = self.word();
            match (word.as_str(), self.items.front().map(String::as_str)) {
                ("forall", Some("|")) => return self.for_each("→"),
                ("exists", Some("|")) => return self.for_each("×"),
                _ => self.atom(&word)?,
            }
        };
        while let Some(next) = self.take(&[".", "["]) {
            if next == "[" {
                found = self.element(&found)?;
                continue;
            }
            static MANY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\[|Vec\b|str$|String$)").unwrap());
            let name = self.word();
            if name == "len" && self.take(&["("]).is_some() {
                self.expect(")")?;
                if !MANY.is_match(&found.of) {
                    return refuse("Rox knows `.len()` only for a slice, an array, a `Vec` or text");
                }
                found = value(format!("(length {})", found.text), "nat").run(format!("{NUMBER}({}.len())?", found.run));
            } else {
                let Some(of) = get(self.scope.structs, &found.of).and_then(|fields| get(fields, &name)) else {
                    return refuse(format!("Rox doesn't know the field `{name}` of `{}`", found.of));
                };
                found = Value { in_range: found.in_range, ..self.typed(format!("{}.{name}", found.text), format!("{}.{name}", found.run), of, "")? };
            }
        }
        Ok(found)
    }

    /// `v[i]`, after its `[`.
    fn element(&mut self, list: &Value) -> Read<Value> {
        let index = self.sum()?;
        self.expect("]")?;
        if self.scope.kind == Kind::Decreases {
            return refuse("`decreases` can't read an element");
        }
        let Some(of) = element(&list.of) else { return refuse("Rox can read an element only of a slice, an array or a `Vec`") };
        if !["nat", "literal"].contains(&index.of.as_str()) {
            return refuse("an index is an unsigned number");
        }
        let otherwise = match number(of) {
            "nat" => "0",
            "int" => "(pos 0)",
            "bool" => "false",
            _ => return refuse(format!("Rox can read an element that is a number or a `bool`, and this is `{of}`")),
        };
        let in_range = [list.in_range.clone(), index.in_range, vec![format!("({} < (length {}))", index.text, list.text)]].concat();
        let run = leaf(format!("(*{}.get(usize::try_from({}).ok()?)?)", list.run, index.run), number(of));
        Ok(Value { in_range, ..value(format!("(get_or {} {} {otherwise})", list.text, index.text), number(of)).run(run) })
    }

    fn atom(&mut self, word: &str) -> Read<Value> {
        let scope = self.scope;
        if word.chars().all(char::is_numeric) {
            return Ok(value(word, "literal").run(format!("{NUMBER}({word}u128)?")));
        }
        if self.each.iter().any(|name| name == word) {
            return Ok(value(each(word), "nat").run(each(word).replace('-', "_")));
        }
        if word == "true" || word == "false" {
            return Ok(value(word, "bool").run(word.to_string()));
        }
        if (word == "old" || word == "new") && self.take(&["("]).is_some() {
            let name = self.word();
            let Some(of) = get(&scope.parameters, &name).and_then(|of| of.strip_prefix("&mut ")) else {
                return refuse(format!("`{word}` needs a parameter that is a `&mut`"));
            };
            if scope.kind != Kind::Ensures {
                return refuse(format!("`{word}` belongs in `ensures`. Here, `{name}` is its value at the call"));
            }
            self.expect(")")?;
            return self.typed(format!("{name}.{word}"), format!("(*{word}_{name})"), of, "");
        }
        if let Some((bits, is_signed)) = unsigned(word).map(|b| (b, false)).or(signed(word).map(|b| (b, true))) {
            self.expect("::")?;
            let limit = self.word();
            let top = u128::MAX >> (128 - bits + u32::from(is_signed));
            let run = format!("{NUMBER}({word}::{limit})?");
            return match (is_signed, limit.as_str()) {
                (false, "MAX") => Ok(value(format!("({top})"), "nat").run(run)),
                (true, "MAX") => Ok(value(format!("(pos {top})"), "int").run(run)),
                (true, "MIN") => Ok(value(format!("((pos 0) -ℤ (pos {}))", top + 1), "int").run(run)),
                _ => refuse(format!("Rox doesn't know `{word}::{limit}`")),
            };
        }
        if word == "result" && scope.kind == Kind::Ensures && get(&scope.parameters, word).is_none() {
            return self.typed("result".to_string(), "rox_result".to_string(), &scope.returns, "");
        }
        if matches!(scope.kind, Kind::Invariant | Kind::Decreases) {
            // A variable may hide a parameter of its name, and we can't see that.
            let given = |fields| get(fields, word).filter(|of: &&String| !of.is_empty());
            let of = given(&scope.locals).or(given(&scope.parameters)).map_or("usize", String::as_str);
            return self.typed(format!("now.{word}"), String::new(), of, "old");
        }
        let Some(of) = get(&scope.parameters, word) else { return refuse(format!("`{word}` isn't a parameter")) };
        if of.starts_with("&mut ") && scope.kind == Kind::Ensures {
            return refuse(format!("say `old({word})` or `new({word})`"));
        }
        self.typed(word.to_string(), format!("old_{word}"), of, "old")
    }

    /// A value of a Rust type, seen through its references. A measure already sees what they point to.
    fn typed(&self, mut text: String, mut run: String, mut of: &str, changing: &str) -> Read<Value> {
        if self.scope.kind == Kind::Decreases {
            return Ok(value(text, number(&of.replace("&mut ", "").replace('&', ""))));
        }
        while let Some(inner) = of.strip_prefix('&') {
            run = format!("(*{run})");
            if let Some(inner) = of.strip_prefix("&mut ") {
                if changing.is_empty() {
                    return refuse("Rox can't follow a `&mut` there");
                }
                (text, of) = (format!("{text}.{changing}"), inner);
            } else {
                (text, of) = (format!("{text}.now"), inner);
            }
        }
        Ok(value(text, number(of)).run(leaf(run, number(of))))
    }
}

/// Makes an `i128` of any whole number, if it fits.
const NUMBER: &str = "crate::rox_tape::number";

/// What stands at a place, if it is a number.
fn leaf(place: String, of: &str) -> String {
    if of == "nat" || of == "int" { format!("{NUMBER}({place})?") } else { place }
}

/// A name that no variable of the author's can have.
fn each(name: &str) -> String {
    format!("{name}-each")
}

fn prop(value: &Value) -> Read<Prop> {
    match (&value.prop, value.of.as_str()) {
        (Some(prop), _) => Ok(prop.clone()),
        (None, "bool") => Ok(Prop::Is(format!("({} ≡ true)", value.text), value.in_range.clone(), value.run.clone())),
        _ => refuse("this is a value, and a rule needs a condition"),
    }
}

fn condition(value: &Value) -> Read<String> {
    prop(value)?.written(true, &[])
}

fn measured(value: &Value) -> Read<String> {
    if ["nat", "literal"].contains(&value.of.as_str()) { Ok(value.text.clone()) } else { refuse("`decreases` needs an unsigned number") }
}

/// Bring two numbers to one type. Only a literal can change its own.
fn numbers(left: Value, right: Value) -> Read<(Value, Value)> {
    let is = |v: &Value, of: &str| v.of == of;
    let known = |v: &Value| is(v, "int") || is(v, "nat") || is(v, "literal");
    if !known(&left) || !known(&right) {
        return refuse("Rox can only compare and add numbers here");
    }
    if is(&left, "int") || is(&right, "int") {
        if is(&left, "nat") || is(&right, "nat") {
            return refuse("this mixes signed and unsigned numbers");
        }
        let lift = |v: Value| if is(&v, "literal") { value(format!("(pos {})", v.text), "int").run(v.run) } else { v };
        return Ok((lift(left), lift(right)));
    }
    Ok((Value { of: "nat".to_string(), ..left }, Value { of: "nat".to_string(), ..right }))
}

fn number(of: &str) -> &str {
    if unsigned(of).is_some() {
        "nat"
    } else if signed(of).is_some() {
        "int"
    } else {
        of
    }
}
