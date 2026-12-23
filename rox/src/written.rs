//! What can be there without a word of its own: what `use other::*` brings, and what a macro's call holds.

use crate::expand::{arms, expanded};
use crate::source::{Token, closing, is_import, tokens};
use crate::without::{STD, Source, is, is_upper, parts, word};
use std::collections::{BTreeMap, BTreeSet};

const DEFINES: [&str; 9] = ["struct", "enum", "union", "trait", "type", "const", "static", "mod", "fn"];
/// Macros that make a name out of parts, so that no word shows it.
const JOINS: [&str; 4] = ["paste", "concat_idents", "concat_bytes", "include"];
#[rustfmt::skip]
const NO_NAMES: [&str; 50] = [
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop",
    "match", "mod", "move", "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where",
    "while", "_", "bool", "char", "str", "u8", "u16", "u32", "u64", "usize", "i32", "i64", "f64",
];

/// All names that `use other::*` could bring from these files, which are those of the other crate and of all that it uses.
/// None if one of them could be missing here.
pub fn brought(sources: &[Source]) -> Option<BTreeSet<String>> {
    let mut found = BTreeSet::new();
    let (mut seen, mut waiting) = (BTreeSet::new(), sources.first().map(|(of, _)| of.clone()).into_iter().collect::<Vec<_>>());
    while let Some(library) = waiting.pop() {
        if seen.insert(library.clone()) {
            let files: Vec<Vec<Token>> = sources.iter().filter(|(of, _)| *of == library).map(|(_, text)| tokens(text)).collect();
            if files.is_empty() {
                return None;
            }
            waiting.extend(defined(&files, &mut found)?);
        }
    }
    Some(found)
}

/// Add the names in one crate that a path could reach, and give the other crates that it passes on.
fn defined(files: &[Vec<Token>], found: &mut BTreeSet<String>) -> Option<Vec<String>> {
    let is_module =
        |name: &str| ["crate", "self", "super"].contains(&name) || files.iter().any(|items| items.windows(2).any(|w| w[0].is("mod") && word(&w[1]) == name));
    let mut others = vec![];
    for items in files {
        // For each open brace, whether what is in it is out of reach of a path.
        let (mut inside, mut hides) = (vec![], false);
        for i in 0..items.len().saturating_sub(1) {
            let (item, following) = (&items[i], &items[i + 1]);
            let is_hidden = inside.last().copied().unwrap_or(false);
            if item.is("{") {
                inside.push(is_hidden || hides);
                hides = false;
            } else if item.is("}") {
                inside.pop();
            } else if item.is(";") {
                hides = false;
            }
            if is_hidden {
                continue;
            }
            hides |= item.is_in(&["impl", "trait", "fn", "struct", "enum", "union", "const", "static"]) && !following.is("!");
            if item.is_in(&JOINS) && following.is_in(&["!", "::"]) {
                return None;
            } else if item.is_in(&DEFINES) || item.is("macro") {
                let name = items[i + 1..].iter().find(|t| !t.is("mut")).filter(|t| t.is_word() && !t.is_in(&NO_NAMES));
                found.extend(name.map(|t| word(t).to_string()));
            } else if item.is_in(&["macro_rules", "proc_macro_derive"]) && i + 2 < items.len() {
                found.insert(word(&items[i + 2]).to_string());
            } else if is_import(items, i) {
                let end = (i..items.len()).find(|&at| items[at].is(";")).unwrap_or(items.len());
                for part in parts(items, i + 1, end) {
                    let words: Vec<&str> = part.path.iter().filter(|t| t.is_word()).map(|t| word(t)).collect();
                    let is_public = i > 0 && (items[i - 1].is("pub") || items[i - 1].is(")"));
                    if part.name != "*" {
                        found.extend((is_public && part.name != "_").then(|| part.name.to_string()));
                    } else if is_public && (["std", "core", "alloc"].contains(&words.first().copied().unwrap_or("")) || words.iter().any(|w| is_upper(w))) {
                        return None; // the names of `std`, or the variants of a type
                    }
                    // All of another crate, or a module of it.
                    let from = words.first().copied().unwrap_or("");
                    let source = if words.len() > 2 && words[words.len() - 2] == "as" { words[words.len() - 3] } else { words.last().copied().unwrap_or("") };
                    if is_public && !is_module(from) && !STD.contains(&from) && (part.name == "*" || !is_upper(source)) {
                        others.push(from.to_string());
                    }
                }
            } else if item.is_word() && following.is("!") && !item.is("macro_rules") && items.get(i + 2).is_some_and(|t| t.is_in(&["{", "(", "["])) {
                // This can write an item named by any word that it is given.
                let given = items[i + 2..closing(items, i + 2).min(items.len())].iter();
                found.extend(given.filter(|t| t.is_word() && !t.is_in(&NO_NAMES)).map(|t| word(t).to_string()));
            }
        }
    }
    Some(others)
}

/// The macros that only add attributes to the items that they are given, as in `cfg_unix! { fn a() {} }`.
pub fn wrappers(read: &[(&str, Vec<Token>)]) -> BTreeSet<String> {
    let mut wrappers = BTreeSet::new();
    // One can hand its items on to another.
    loop {
        let mut found: BTreeMap<String, bool> = BTreeMap::new();
        for (_, items) in read {
            for at in (0..items.len()).filter(|&i| items[i].is("macro_rules") && is(items, i + 1, "!") && i + 3 < items.len()) {
                let does = only_wraps(items, at + 4, closing(items, at + 3), &wrappers);
                *found.entry(word(&items[at + 2]).to_string()).or_insert(true) &= does;
            }
        }
        let now: BTreeSet<String> = found.into_iter().filter(|(_, does)| *does).map(|(name, _)| name).collect();
        if now == wrappers {
            return now;
        }
        wrappers = now;
    }
}

/// Whether each arm of a macro takes items and gives them back.
fn only_wraps(items: &[Token], mut at: usize, stop: usize, others: &BTreeSet<String>) -> bool {
    let mut any = false;
    while at < stop {
        let takes = closing(items, at);
        let gives = takes + 3; // after `=>`, which is two signs or one
        let gives = if is(items, takes + 1, "=>") { takes + 2 } else { gives };
        if gives >= stop || !items[gives].is_in(&["{", "(", "["]) {
            return false;
        }
        let end = closing(items, gives);
        // It can take a condition first, as in `cfg_any! { #![any(a, b)] fn c() {} }`. An attribute of the items could choose among them.
        let first = if items[at + 1].is("#") && is(items, at + 2, "!") { closing(items, at + 3) + 1 } else { at + 1 };
        let is_same = match (&items[first.min(takes)..takes].iter().map(|t| t.text.as_str()).collect::<Vec<_>>()[..], &left(&items[gives + 1..end])[..]) {
            (["$", "(", "$", name, ":", "item", ")", "*"], ["$", "(", "$", given, ")", "*"]) => name == given,
            (["$", name, ":", "item"], ["$", given]) => name == given,
            (["$", "(", "$", name, ":", "item", ")", "*"], [other, "!", "{", "$", "(", "$", given, ")", "*", "}"]) => name == given && others.contains(*other),

            // A `cfg` that is off left nothing.
            (["$", "(", "$", _, ":", "item", ")", "*"], ["$", "(", ")", "*"] | []) | (["$", _, ":", "item"], []) => true,

            _ => false,
        };
        if !is_same {
            return false;
        }
        any = true;
        at = end + 1 + usize::from(is(items, end + 1, ";"));
    }
    any
}

/// Of the macros that `wrappers` finds: whether each writes exactly the items that it gets, or nothing. Not those that add something.
/// What a `cfg` turns off has to be gone from these files.
pub fn hands_on(read: &[Vec<Token>], wrappers: &BTreeSet<String>) -> BTreeMap<String, bool> {
    let mut found: BTreeMap<String, bool> = BTreeMap::new();
    let definitions = || read.iter().flat_map(|items| (0..items.len()).filter(|&i| items[i].is("macro_rules") && i + 3 < items.len()).map(move |i| (items, i)));
    // One can hand its items on to another.
    for _ in 0..wrappers.len() {
        let mut now: BTreeMap<String, Option<bool>> = BTreeMap::new();
        for (items, at) in definitions().filter(|(items, i)| wrappers.contains(word(&items[i + 2]))) {
            let does = arms(items, at + 3).and_then(|arms| {
                let each: Vec<Option<bool>> = arms.iter().map(|(_, writes)| hands(writes, &found)).collect();
                each.iter().all(|one| *one == each[0]).then_some(*each.first()?).flatten()
            });
            now.entry(word(&items[at + 2]).to_string()).and_modify(|other| *other = other.filter(|o| Some(*o) == does)).or_insert(does);
        }
        let now: BTreeMap<String, bool> = now.into_iter().filter_map(|(name, does)| Some((name, does?))).collect();
        if now == found {
            break;
        }
        found = now;
    }
    found
}

fn hands(writes: &[Token], others: &BTreeMap<String, bool>) -> Option<bool> {
    match &writes.iter().map(|t| t.text.as_str()).collect::<Vec<_>>()[..] {
        ["$", "(", "$", _, ")", "*"] | ["$", _] => Some(true),
        ["$", "(", ")", "*"] | [] => Some(false),
        [other, "!", "{", "$", "(", "$", _, ")", "*", "}"] => others.get(*other).copied(),
        _ => None,
    }
}

/// The words without the attributes.
fn left(items: &[Token]) -> Vec<&str> {
    let (mut found, mut at) = (vec![], 0);
    while at < items.len() {
        let bracket = at + 1 + usize::from(is(items, at + 1, "!"));
        if items[at].is("#") && is(items, bracket, "[") {
            at = closing(items, bracket) + 1;
        } else {
            found.push(items[at].text.as_str());
            at += 1;
        }
    }
    found
}

/// The type in a call of `pin_project!`, and the names in `#[project = Name]` that the macro gives to the types that it writes.
pub fn projected(items: &[Token]) -> Option<(String, Vec<String>)> {
    let at = items.iter().position(|t| t.is_in(&["struct", "enum"]))?;
    let given = items.windows(3).filter(|w| w[0].text.starts_with("project") && w[1].is("=") && w[2].is_word());
    Some((word(items.get(at + 1)?).to_string(), given.map(|w| word(&w[2]).to_string()).collect()))
}

/// What a macro's call can write, so that all of it can go.
#[derive(Debug, Default, PartialEq)]
pub struct Written {
    pub items: BTreeSet<String>,
    /// The methods of a trait, or of the impl that the call is in.
    pub methods: BTreeSet<String>,
    /// The methods in its own impls, with their types.
    pub own_methods: BTreeSet<(String, String)>,
    /// The trait and the type of each impl that it writes. The trait's name is empty if there is none.
    pub impls: BTreeSet<(String, String)>,
}

/// The macros of a crate, and how deep in their calls of each other we are.
struct Reader<'a> {
    read: &'a [(&'a str, Vec<Token>)],
    left: usize,
    found: Written,
}

/// What a call of this macro of the crate can write, by its rules. None if they don't show it.
pub fn written(read: &[(&str, Vec<Token>)], name: &str, given: &[Token], in_impl: bool) -> Option<Written> {
    let mut reader = Reader { read, left: 40, found: Written::default() };
    reader.call(name, given, in_impl)?;
    Some(reader.found)
}

/// The tokens between commas, if no generic type can have one of its own.
fn arguments(given: &[Token]) -> Option<Vec<&[Token]>> {
    let (mut found, mut start, mut at) = (vec![], 0, 0);
    while at < given.len() {
        if given[at].is(",") {
            found.push(&given[start..at]);
            start = at + 1;
        } else if given[at].is_in(&["(", "[", "{"]) {
            at = closing(given, at);
        } else if given[at].is("<") {
            if at == 0 || !given[at - 1].is("::") {
                return None; // `a < b, c > d` or a type
            }
            at = after_generics(given, at) - 1;
        }

        at += 1;
    }
    if start < given.len() {
        found.push(&given[start..]);
    }
    Some(found)
}

/// The names in `$a:ident, $b:ty`, if an arm takes just that.
fn parameters(matcher: &[Token]) -> Option<Vec<&str>> {
    let each = matcher.split(|t| t.is(",")).filter(|part| !part.is_empty());
    each.map(|part| (part.len() == 4 && part[0].is("$") && part[1].is_word() && part[2].is(":") && !part[3].is("tt")).then(|| part[1].text.as_str())).collect()
}

/// The names in `$a:ident, $b:ty,` that come before anything else.
fn first_parameters(matcher: &[Token]) -> Vec<&str> {
    let parts = matcher.split(|t| t.is(",")).map_while(|part| parameters(part).filter(|names| names.len() == 1));
    let mut found: Vec<&str> = parts.flatten().collect();
    // `$a:ident $(..)*` has no comma after it, so that isn't the end of it.
    found.truncate(matcher.iter().filter(|t| t.is(",")).count());
    found
}

/// The name in `$($t:tt)*`, if an arm takes just that.
fn takes_all(matcher: &[Token]) -> Option<&str> {
    match matcher {
        [a, b, c, name, d, kind, e, f] => {
            let is_all = a.is("$") && b.is("(") && c.is("$") && d.is(":") && kind.is_in(&["tt", "item"]) && e.is(")") && f.is_in(&["*", "+"]);
            is_all.then_some(name.text.as_str())
        }
        _ => None,
    }
}

/// An arm's body with all that the call gives in place of `$($t)*`.
fn filled_with_all(body: &[Token], name: &str, given: &[Token]) -> Vec<Token> {
    let (mut made, mut at) = (vec![], 0);
    while at < body.len() {
        let is_it = |w: &[Token]| w[0].is("$") && w[1].is("(") && w[2].is("$") && w[3].is(name) && w[4].is(")") && w[5].is_in(&["*", "+"]);
        if body.get(at..at + 6).is_some_and(is_it) {
            made.extend_from_slice(given);
            at += 6;
        } else {
            made.push(body[at].clone());
            at += 1;
        }
    }
    made
}

/// An arm's body with what the call gives in place of the names.
fn filled(body: &[Token], names: &[&str], given: &[&[Token]]) -> Vec<Token> {
    let (mut made, mut at) = (vec![], 0);
    while at < body.len() {
        let name = body.get(at + 1).filter(|_| body[at].is("$"));
        match name.and_then(|name| names.iter().position(|each| name.is(each))) {
            Some(which) => {
                made.extend_from_slice(given[which]);
                at += 2;
            }
            None => {
                made.push(body[at].clone());
                at += 1;
            }
        }
    }
    made
}

impl Reader<'_> {
    fn call(&mut self, name: &str, given: &[Token], in_impl: bool) -> Option<()> {
        self.left = self.left.checked_sub(1)?;
        if name == "thread_local" {
            return self.body(given, &[], in_impl); // `static A: T = a;`, and it writes `A`
        }
        let arguments = arguments(given);
        let mut any = false;
        for (_, items) in self.read {
            for at in (0..items.len()).filter(|&i| items[i].is("macro_rules") && items.get(i + 2).is_some_and(|t| t.is(name)) && i + 3 < items.len()) {
                if let Some(made) = arms(items, at + 3).and_then(|arms| expanded(&arms, given, "crate")) {
                    any = true;
                    self.body(&made, &[], in_impl)?;
                    continue;
                }
                let (mut at, stop) = (at + 4, closing(items, at + 3));
                while at < stop {
                    let gives = closing(items, at) + 2;
                    if gives >= stop || !items[gives].is_in(&["{", "(", "["]) {
                        return None;
                    }
                    let (matcher, end) = (&items[at + 1..gives - 2], closing(items, gives));
                    let body = &items[gives + 1..end];
                    if let Some(all) = takes_all(matcher) {
                        any = true;
                        self.body(&filled_with_all(body, all, given), given, in_impl)?;
                        at = end + 1 + usize::from(is(items, end + 1, ";"));
                        continue;
                    }
                    match (parameters(matcher), &arguments) {
                        (Some(names), Some(given)) if names.len() == given.len() => {
                            any = true;
                            self.body(&filled(body, &names, given), &[], in_impl)?;
                        }
                        (Some(_), Some(_)) => {} // takes another number of them
                        _ => {
                            any = true;
                            let names = first_parameters(matcher);
                            let known = arguments.as_deref().filter(|given| given.len() >= names.len()).unwrap_or_default();
                            let names = if known.is_empty() { &[] } else { &names[..] };
                            self.body(&filled(body, names, known), given, in_impl)?;
                        }
                    }
                    at = end + 1 + usize::from(is(items, end + 1, ";"));
                }
            }
        }
        any.then_some(())
    }

    /// Whether all arms of a macro of this crate are `$($t:tt)*`, so that they make no difference between tokens.
    fn only_takes_all(&self, name: &str) -> bool {
        let mut any = false;
        for (_, items) in self.read {
            for at in (0..items.len()).filter(|&i| items[i].is("macro_rules") && items.get(i + 2).is_some_and(|t| t.is(name)) && i + 4 < items.len()) {
                let first = closing(items, at + 4).min(items.len());
                any = true;
                let next = first + 2;
                let is_only_arm = next < items.len() && closing(items, next) + 2 >= closing(items, at + 3);
                if !is_only_arm || takes_all(&items[at + 5..first]).is_none() {
                    return false;
                }
            }
        }
        any
    }

    /// Add what one arm's body writes. For a `$name` that is still in it, that could be anything given.
    fn body(&mut self, body: &[Token], tokens: &[Token], in_impl: bool) -> Option<()> {
        let given: BTreeSet<String> =
            tokens.iter().filter(|t| t.is_word() && !t.is_in(&["as", "crate", "self", "super", "pub", "_"])).map(|t| word(t).to_string()).collect();
        // For each open brace, whether it is of an impl or a trait, and whether nothing in it can be named from outside.
        let (mut inside, mut next): (Vec<(bool, bool)>, (bool, bool)) = (vec![], (false, false));
        let mut of_impl: BTreeSet<String> = BTreeSet::new();
        let mut at = 0;
        while at < body.len() {
            let (is_impl, is_hidden) = inside.last().copied().unwrap_or((in_impl, false));
            let item = &body[at];
            if item.is("{") {
                inside.push((is_impl || next.0, is_hidden || next.1));
                next = (false, false);
            } else if item.is("}") {
                inside.pop();
                if !inside.last().is_some_and(|open| open.0) {
                    of_impl.clear();
                }
            } else if item.is(";") {
                next = (false, false);
            }
            if is_hidden || next.1 {
                at += 1;
                continue;
            }
            if item.is_word() && is(body, at + 1, "!") && !is(body, at + 2, "=") {
                let end = closing(body, at + 2).min(body.len());
                let inner = body.get(at + 3..end)?;
                if item.is("pin_project") && !is_impl {
                    if inner.windows(2).any(|w| w[0].text.starts_with("project") && w[1].is("=")) {
                        return None;
                    }
                    at += 2; // it writes the type that it is given, which comes next
                    continue;
                }
                if !of_impl.is_empty() {
                    return None;
                }
                let passes_on = matches!(inner, [a, b, c, _, e, f] if a.is("$") && b.is("(") && c.is("$") && e.is(")") && f.is_in(&["*", "+"]));
                if passes_on && self.only_takes_all(&item.text) {
                    self.call(&item.text, tokens, is_impl)?; // that and more
                } else if inner.iter().any(|t| t.is("$")) {
                    return None;
                } else {
                    self.call(&item.text, inner, is_impl)?;
                }
                at = end + 1;
                continue;
            }
            if item.is_in(&["use", "extern", "macro_rules", "union"]) {
                return None; // it can bring in any name
            }
            if item.is("$") && is_whole_item(body, at) {
                if tokens.is_empty() || !of_impl.is_empty() {
                    return None;
                }
                // What is written there comes from the call.
                self.left = self.left.checked_sub(1)?;
                self.body(tokens, &[], is_impl)?;
                at += 2;
                continue;
            }
            if item.is("impl") {
                let end = (at..body.len()).find(|&i| body[i].is("{"))?;
                let of = (at..end).find(|&i| body[i].is("for") && !is(body, i + 1, "<")).map_or_else(|| after_generics(body, at + 1), |i| i + 1);
                let to = (of..end).find(|&i| body[i].is_in(&["<", "where"])).unwrap_or(end);
                let is_for_a_trait = body[at..end].iter().enumerate().any(|(i, t)| t.is("for") && !is(body, at + i + 1, "<"));
                of_impl = match body[of..to].iter().rfind(|t| t.is_word()) {
                    // Its methods are then those of any type.
                    _ if body[of..to].iter().any(|t| t.is("$")) && !is_for_a_trait => BTreeSet::new(),
                    _ if body[of..to].iter().any(|t| t.is("$")) => given.clone(),

                    Some(name) => [word(name).to_string()].into(),
                    None => return None,
                };
                let first = after_generics(body, at + 1);
                let path = &body[first.min(of)..if is_for_a_trait { of - 1 } else { first.min(of) }];
                let name = path.split(|t| t.is("<")).next().and_then(|path| path.iter().rfind(|t| t.is_word())).map_or(String::new(), |t| word(t).to_string());
                self.found.impls.extend(of_impl.iter().map(|of| (name.clone(), of.clone())));

                next.0 = true;
                at = end;
                continue;
            }
            if item.is_in(&DEFINES) {
                let names: Vec<String> = match body[at + 1..].iter().find(|t| !t.is("mut")) {
                    Some(name) if name.is("$") => given.iter().cloned().collect(),
                    Some(name) if name.is_word() && !name.is_in(&NO_NAMES) => vec![word(name).to_string()],
                    _ => vec![],
                };
                if !is_impl {
                    self.found.items.extend(names);
                } else if of_impl.is_empty() {
                    self.found.methods.extend(names);
                } else {
                    self.found.own_methods.extend(of_impl.iter().flat_map(|of| names.iter().map(|name| (of.clone(), name.clone()))));
                }
                next.0 |= item.is("trait");
                next.1 |= !item.is_in(&["trait", "mod"]);
            }
            at += 1;
        }
        Some(())
    }
}

/// Where a type starts after `impl<..>`.
fn after_generics(body: &[Token], at: usize) -> usize {
    if !is(body, at, "<") {
        return at;
    }
    let mut open = 0;
    for (i, token) in body.iter().enumerate().skip(at) {
        open += i32::from(token.is("<")) - i32::from(token.is(">"));
        if open == 0 {
            return i + 1;
        }
    }
    body.len()
}

/// Whether `$name` stands where an item could, and not inside a header or a type.
fn is_whole_item(body: &[Token], at: usize) -> bool {
    let is_start = at == 0 || body[at - 1].is_in(&[";", "}", "{", "]"]) || body[at - 1].is("(") && at > 1 && body[at - 2].is("$");
    is_start && !is(body, at + 1, "(") && !body.get(at + 2).is_some_and(|t| t.is_word() || t.is_in(&["(", ":", ",", "$", "::", "<"]))
}
