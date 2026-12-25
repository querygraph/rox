//! What needs a trait that some type has lost.
//!
//! Without `impl Default for A`, `A` also loses the trait `Via` of `impl<T: Default> Via for T`. If `r.k()` meant the `k` of `Via`, it could
//! then find another `k`, such as one for `&T`. So we lose each method that such an impl gives, if the type that lacks it could find
//! another of that name, and the crate can have a value of that type. We go by the words of its header.

use crate::reach::reached;
use crate::source::{Token, body_or_end, closing, is_import, says, tokens};
use crate::without::{FALLBACK, is};
use std::collections::{BTreeMap, BTreeSet};

/// Each trait of `std` with one of its methods that takes `self`, which `examples/std_methods.rs` lists.
const OF_STD: &str = include_str!("std_methods.txt");

fn word(token: &Token) -> &str {
    token.text.strip_prefix("r#").unwrap_or(&token.text)
}

/// Whether the function whose name is at `at` takes `self`.
pub fn takes_self(items: &[Token], at: usize) -> bool {
    let end = (at..items.len()).find(|&i| items[i].is_in(&["{", ";", "->"])).unwrap_or(items.len());
    items[at..end].iter().any(|t| t.is("self"))
}

/// The methods in the braces at `block`. One whose name a macro is given has the name `$`.
fn methods(items: &[Token], block: usize) -> impl Iterator<Item = String> {
    let is_method = |i: &usize| items[*i].is("fn") && items.get(i + 1).is_some_and(|t| t.is_word() || t.is("$")) && takes_self(items, i + 1);
    (block..closing(items, block)).filter(is_method).map(|i| word(&items[i + 1]).to_string())
}

/// `$` if a macro writes some of what is in the braces at `block`.
fn made(items: &[Token], block: usize) -> Option<String> {
    let end = closing(items, block);
    let mut i = block + 1;
    while i < end {
        if items[i].is("!") && items[i - 1].is_word() && !items[i - 1].is("macro_rules") {
            return Some("$".to_string());
        }
        i = if items[i].is_in(&["{", "(", "["]) { closing(items, i) } else { i } + 1;
    }
    None
}

fn is_name(items: &[Token], at: usize) -> bool {
    items.get(at).is_some_and(|t| t.is_word() && !t.is("_"))
}

/// Each function and constant in the braces at `block`. `W::<A>::IS` can find that of a trait if `W<A>` has none of its own.
fn all_of(items: &[Token], block: usize) -> impl Iterator<Item = String> {
    let is_one = |i: &usize| items[*i].is_in(&["fn", "const"]) && items.get(i + 1).is_some_and(|t| t.is_word() && !t.is("fn"));
    (block..closing(items, block)).filter(is_one).map(|i| word(&items[i + 1]).to_string())
}

/// Where the macros of some files are, and where each is called. Reading that once saves minutes on a large project.
pub struct Calls<'a> {
    files: &'a [&'a [Token]],
    /// For each file, where each `macro_rules!` starts and ends.
    rules: Vec<Vec<(usize, usize)>>,
    /// For each file, each call of a macro, by the macro's name.
    calls: Vec<BTreeMap<String, Vec<usize>>>,
    /// What the calls of some macros are given, once it was asked.
    known: std::cell::RefCell<BTreeMap<BTreeSet<String>, BTreeSet<String>>>,
}

fn rules(items: &[Token]) -> Vec<(usize, usize)> {
    let starts = (0..items.len()).filter(|&i| says(items, i, &["macro_rules", "!"]) && i + 3 < items.len());
    starts.map(|i| (i, closing(items, i + 3))).collect()
}

impl<'a> Calls<'a> {
    pub fn new(files: &'a [&'a [Token]]) -> Calls<'a> {
        let calls = |items: &&[Token]| {
            let mut found: BTreeMap<String, Vec<usize>> = BTreeMap::new();
            for i in 0..items.len().saturating_sub(2) {
                if items[i].is_word() && items[i + 1].is("!") && items[i + 2].is_in(&["(", "[", "{"]) {
                    found.entry(word(&items[i]).to_string()).or_default().push(i);
                }
            }
            found
        };
        Calls { files, rules: files.iter().map(|items| rules(items)).collect(), calls: files.iter().map(calls).collect(), known: Default::default() }
    }

    /// If what is at `at` stands in a macro, the words that any call of that macro is given, also through other macros.
    pub fn given(&self, items: &[Token], at: usize) -> BTreeSet<String> {
        let here = self.files.iter().position(|file| std::ptr::eq(*file, items));
        let around = here.map_or_else(|| rules(items), |i| self.rules[i].clone());
        let mut names: BTreeSet<String> =
            around.into_iter().filter(|(from, to)| (*from..*to).contains(&at)).map(|(from, _)| word(&items[from + 2]).to_string()).collect();
        // Most places stand in no macro.
        if names.is_empty() {
            return BTreeSet::new();
        }
        let asked = names.clone();
        if let Some(found) = self.known.borrow().get(&asked) {
            return found.clone();
        }
        let mut found = BTreeSet::new();
        loop {
            let before = names.len();
            for ((items, rules), calls) in self.files.iter().zip(&self.rules).zip(&self.calls) {
                let of: Vec<usize> = names.iter().filter_map(|name| calls.get(name)).flatten().copied().collect();
                for call in of {
                    found.extend(items[call + 3..closing(items, call + 2)].iter().filter(|t| t.is_word()).map(|t| word(t).to_string()));
                    names.extend(rules.iter().filter(|(from, to)| (*from..*to).contains(&call)).map(|(from, _)| word(&items[from + 2]).to_string()));
                }
            }
            if names.len() == before {
                self.known.borrow_mut().insert(asked, found.clone());
                return found;
            }
        }
    }
}

/// The second of each pair whose first is `by`. The pairs are in order, so no other has to be read: a large project has very many.
fn of_trait<'a>(pairs: &'a BTreeSet<(String, String)>, by: &'a str) -> impl Iterator<Item = &'a String> {
    pairs.range((by.to_string(), String::new())..).take_while(move |(first, _)| first == by).map(|(_, second)| second)
}

/// The lost traits of this name. They are in order too.
fn lost<'a>(gone: &'a Gone, name: &'a str) -> impl Iterator<Item = &'a (String, String, String)> {
    gone.range((name.to_string(), String::new(), String::new())..).take_while(move |(first, ..)| first == name)
}

/// A type or a name that we can't tell.
pub const ANY: &str = "*";
/// What `std` gives every type that has some other trait.
const FOR_ALL: [&str; 13] =
    ["borrow", "borrow_mut", "by_ref", "clone", "clone_from", "clone_into", "into", "into_future", "into_iter", "to_owned", "to_string", "try_into", "type_id"];
/// A type of `std` around one that has lost a trait of `std`, such as a `Box`, which then lacks it too.
const AROUND: &str = "+";
/// What such types have of their own accord.
const OF_AROUND: [&str; 9] = ["as_mut", "as_ref", "default", "deref", "deref_mut", "extend", "from", "from_iter", "iter"];
/// What the traits of `std` have without `self`.
const STATIC: [&str; 6] = ["default", "from", "from_iter", "from_str", "try_from", "type_id"];

/// Types of `std` without a size or a `Deref`. In Rattle, no type parameter can be one of them, nor a `dyn`, so a blanket impl never is for one.
pub const NO_SIZE: [&str; 3] = ["CStr", "OsStr", "Path"];
pub const DYN: &str = "dyn";

/// A trait that a type has lost: its name, the type's, and that of what the trait gets, as in `From<u8>`.
pub type Gone = BTreeSet<(String, String, String)>;

/// What the files of some crates give their types.
#[derive(Debug, Default, PartialEq)]
pub struct Given {
    /// Each trait, also of `std`, with each method that takes `self`. Where a macro writes some, one of them is `$`.
    methods: BTreeSet<(String, String)>,
    /// The same for these files, with constants and functions that take no `self`.
    others: BTreeSet<(String, String)>,
    /// How many impls each trait has for a type.
    impls: BTreeMap<(String, String), usize>,
    /// How often a type has a function of its own of this name.
    own: BTreeMap<(String, String), usize>,
    types: BTreeSet<String>,
    /// Other names for types.
    aliases: BTreeSet<String>,
    traits: BTreeSet<String>,
    /// What the first files call the types that they are given, as in `fn f<T>()`, and perhaps some more.
    params: BTreeSet<String>,
    /// The words within reach of the first files. See `reach.rs`.
    reached: BTreeSet<String>,
    /// The words in the macros of the first files. A crate above can give those a value of any type.
    written: BTreeSet<String>,
}

/// The header of an impl.
struct Header<'a> {
    generic: BTreeSet<&'a str>,
    of_trait: Option<&'a str>,
    /// Where the trait's name and its type begin.
    trait_at: usize,
    type_at: usize,
    /// Where the bounds after `where` begin, or the braces.
    bounds: usize,
}

/// The impl at `at`, whose braces are at `end`.
fn header(items: &[Token], at: usize, end: usize) -> Header<'_> {
    let (mut depth, mut generic, mut after) = (0, BTreeSet::new(), at + 1);
    let turn = |i: usize| i32::from(items[i].is("<")) - i32::from(items[i].is(">") && !is(items, i - 1, "-"));
    if is(items, at + 1, "<") {
        for i in at + 1..end {
            if depth == 1 && items[i].is_word() && items[i - 1].is_in(&["<", ",", "const"]) {
                generic.insert(word(&items[i]));
            }
            depth += turn(i);
            if depth == 0 {
                after = i + 1;
                break;
            }
        }
    }
    let (mut split, mut bounds) = (None, end);
    for i in after..end {
        if depth == 0 && items[i].is("for") && !is(items, i + 1, "<") && split.is_none() {
            split = Some(i);
        } else if depth == 0 && items[i].is("where") {
            bounds = i;
            break;
        }
        depth += turn(i);
    }
    let path = split.map(|split| (after..split).take_while(|&i| !items[i].is("<")).filter(|&i| items[i].is_word() || items[i].is("$")).last().unwrap_or(after));
    Header {
        generic,
        of_trait: path.map(|i| if items[i - 1].is("$") { "$" } else { word(&items[i]) }),
        trait_at: path.unwrap_or(after),
        type_at: split.map_or(after, |i| i + 1),
        bounds,
    }
}

impl Given {
    /// What the files of a crate, those of the crates below and `std` give.
    pub fn new<'a>(own: impl Iterator<Item = &'a [char]>, below: impl Iterator<Item = &'a [char]>) -> Given {
        let mut read: Vec<Vec<Token>> = own.map(tokens).collect();
        let count = read.len();
        read.extend(below.map(tokens));
        let mut found =
            Given { methods: OF_STD.lines().filter_map(|line| line.split_once(' ')).map(|(of, name)| (of.into(), name.into())).collect(), ..Given::default() };
        for items in &read {
            let mut i = 0;
            while i + 1 < items.len() {
                let starts = i == 0 || items[i - 1].is_in(&[";", "{", "}", "]", "unsafe", "default", "pub", ")", "auto"]);
                let name = Some(&items[i + 1]).filter(|t| t.is_word()).map(|t| word(t).to_string());
                if items[i].is_in(&["struct", "enum", "union"]) {
                    found.types.extend(name);
                } else if items[i].is("type") {
                    found.aliases.extend(name);
                } else if is_import(items, i) {
                    let end = (i..items.len()).find(|&j| items[j].is(";")).unwrap_or(items.len());
                    found.aliases.extend((i..end).filter(|&j| items[j].is("as") && is_name(items, j + 1)).map(|j| word(&items[j + 1]).to_string()));
                    i = end;
                } else if starts && items[i].is_in(&["impl", "trait"]) {
                    // What an impl calls `Error` is no name for others.
                    i = body_or_end(items, i).map_or(i, |b| if items[b].is("{") { closing(items, b) } else { b });
                }
                i += 1;
            }
        }
        for items in &read {
            for at in 0..items.len().saturating_sub(1) {
                if says(items, at, &["derive", "("]) {
                    let Some(of) = derived_for(items, at) else { continue };
                    for name in items[at + 2..closing(items, at + 1)].iter().filter(|t| t.is_word()) {
                        *found.impls.entry((word(name).to_string(), word(&items[of]).to_string())).or_default() += 1;
                    }
                    continue;
                }
                let Some(block) = Some(at).filter(|&i| items[i].is_in(&["trait", "impl"])).and_then(|i| body_or_end(items, i)).filter(|&b| items[b].is("{"))
                else {
                    continue;
                };
                if items[at].is("trait") {
                    let by = word(&items[at + 1]).to_string();
                    found.traits.insert(by.clone());
                    found.methods.extend(methods(items, block).chain(made(items, block)).map(|name| (by.clone(), name)));
                    found.others.extend(all_of(items, block).map(|name| (by.clone(), name)));
                    continue;
                }
                let head = header(items, at, block);
                let of = found.type_at(items, head.type_at, head.bounds, &head.generic);
                if let Some(name) = head.of_trait {
                    // It could be any, if it is known by another name.
                    let name = if found.aliases.contains(name) { "$" } else { name };
                    *found.impls.entry((name.to_string(), of)).or_default() += 1;
                } else {
                    for name in all_of(items, block).chain(methods(items, block).filter(|name| name == "$")).chain(made(items, block)) {
                        *found.own.entry((of.clone(), name)).or_default() += 1;
                    }
                }
            }
        }
        // A macro can write `type $name = ..` or `use .. as $name`.
        let names: BTreeSet<&str> = read.iter().flat_map(|items| renaming(items)).collect();
        for items in &read {
            for i in (1..items.len().saturating_sub(1)).filter(|&i| items[i].is("!") && names.contains(word(&items[i - 1]))) {
                let given = &items[i + 1..closing(items, i + 1).clamp(i + 1, items.len())];
                found.params.extend(given.iter().filter(|t| t.is_word()).map(|t| word(t).to_string()));
            }
        }
        let all: Vec<&[Token]> = read.iter().map(Vec::as_slice).collect();
        for items in &all[..count] {
            for i in 1..items.len() {
                // `impl<T>`, `fn f<T>`, `for<T>`.
                let starts = items[i].is("<") && (items[i - 1].is_in(&["impl", "for"]) || i > 1 && items[i - 2].is_in(&PARAMS));
                if starts {
                    let mut depth = 0;
                    let end = (i..items.len()).find(|&j| {
                        depth += i32::from(items[j].is("<")) - i32::from(items[j].is(">") && !is(items, j - 1, "-"));
                        depth == 0
                    });
                    let end = end.unwrap_or(items.len());
                    let is_first = |j: &usize| items[*j].is_word() && items[j - 1].is_in(&["<", ","]);
                    found.params.extend((i + 1..end).filter(is_first).map(|j| word(&items[j]).to_string()));
                }
            }
            for i in (0..items.len()).filter(|&i| says(items, i, &["macro_rules", "!"]) && i + 3 < items.len()) {
                found.written.extend(items[i + 3..closing(items, i + 3)].iter().filter(|t| t.is_word()).map(|t| word(t).to_string()));
            }
        }
        let of = |items: &[Token], at: usize, block: usize| {
            let head = header(items, at, block);
            Some(found.type_at(items, head.type_at, head.bounds, &head.generic)).filter(|of| found.types.contains(of))
        };
        found.reached = reached(&all[..count], &all[count..], &of);
        found
    }

    /// Whether one of these methods can be the one that a call names after the type `of`, or after anything if there is none.
    pub fn loses(&self, needed: &Needed, of: Option<&str>, name: &str) -> bool {
        let unsure = [&self.aliases, &self.params, &self.traits, &self.written];
        let is_sure = |of: &str| (self.types.contains(of) || COMMON.contains(&of)) && !unsure.iter().any(|names| names.contains(of)) && !is_of_std(of);
        let sure = of.filter(|of| is_sure(of));
        needed.iter().any(|(by, method)| method == name && sure.is_none_or(|of| of == by || [ANY, AROUND, "$"].contains(&by.as_str())))
    }

    /// Whether a function of this name takes a number whose type could turn out to be another.
    pub fn loses_function(&self, needed: &Needed, name: &str) -> bool {
        needed.contains(&(FUNCTION.to_string(), name.to_string()))
    }

    /// Whether the crate can call this method on a value of this type, as far as we can tell.
    fn reaches(&self, of: &str, name: &str) -> bool {
        !self.types.contains(of) || self.reached.contains(of) || self.written.contains(name)
    }

    /// The name of the type that begins at `start`, behind any reference, or `ANY`.
    pub fn type_at(&self, items: &[Token], start: usize, end: usize, generic: &BTreeSet<&str>) -> String {
        let is_mark = |t: &Token| t.is_in(&["&", "&&", "mut", "'"]) || t.text.starts_with('\'');
        let mut i = (start..end).find(|&i| !is_mark(&items[i])).unwrap_or(end);
        while i + 2 < end && items[i].is_word() && items[i + 1].is("::") && items[i + 2].is_word() {
            // `T::Item` can be anything.
            if generic.contains(word(&items[i])) || items[i].is("Self") {
                return ANY.to_string();
            }
            i += 2;
        }
        let Some(name) = items.get(i).filter(|t| i < end && t.is_word() && !t.is_in(&["dyn", "impl", "Self", "fn", "for", "unsafe", "extern", "const"])) else {
            return ANY.to_string();
        };
        let name = word(name);
        if generic.contains(name) || self.aliases.contains(name) { ANY.to_string() } else { name.to_string() }
    }

    /// Whether another trait than `by` could give this type of `std` a method of this name. It can't get one in any other way.
    fn has_other_trait(&self, of: &str, name: &str, by: &str, traits_of: &BTreeMap<&str, Vec<&str>>) -> bool {
        let named = [name, "$"].into_iter().filter_map(|method| traits_of.get(method)).flatten();
        let others: BTreeSet<&str> = named.copied().filter(|each| *each != by).collect();
        let is_for = |to: &str| [of, ANY, "$"].contains(&to);
        // A macro can write an impl whose trait we can't tell.
        let is_unclear = || self.own.contains_key(&(ANY.to_string(), name.to_string()));
        others.iter().any(|each| is_of_std(each))
            || !others.is_empty() && (is_unclear() || self.impls.keys().any(|(each, to)| is_for(to) && (each == "$" || others.contains(each.as_str()))))
    }

    /// Whether a value of this type could find a method of this name elsewhere than in one impl of `of_trait`, or than in one of its own.
    fn has_another(&self, of: &str, name: &str, of_trait: Option<&str>) -> bool {
        let count = |by: &str, of: &str| self.impls.get(&(by.to_string(), of.to_string())).copied().unwrap_or(0);
        let own = |name: &str| self.own.get(&(of.to_string(), name.to_string())).copied().unwrap_or(0);
        if of == AROUND {
            let is_other = |((by, of), n): (&(String, String), &usize)| {
                let has = |name: &str| self.methods.contains(&(by.clone(), name.to_string())) || self.others.contains(&(by.clone(), name.to_string()));
                !self.types.contains(of) && (by == "$" || has(name) || has("$")) && *n > usize::from(Some(by.as_str()) == of_trait)
            };
            return FOR_ALL.contains(&name) || OF_AROUND.contains(&name) || self.impls.iter().any(is_other);
        }
        if of == ANY || name == "$" || !self.types.contains(of) || FOR_ALL.contains(&name) || STATIC.contains(&name) {
            return true;
        }
        // It could go on to what it leads to. In a macro, `impl $of for A` can be of any trait.
        if ["Deref", "DerefMut", "$"].iter().any(|by| count(by, of) + count(by, ANY) > 0) {
            return true;
        }
        if own(name) + own("$") > usize::from(of_trait.is_none()) || self.own.contains_key(&(ANY.to_string(), name.to_string())) {
            return true;
        }
        let gives = self.methods.iter().chain(&self.others).filter(|(_, method)| method == name || method == "$").map(|(by, _)| by.as_str());
        gives.collect::<BTreeSet<_>>().into_iter().any(|by| count(by, of) + count(by, ANY) > usize::from(Some(by) == of_trait))
    }
}

/// Whether `std` has a trait of this name with a method.
/// The macros that write another name for a type, and those that call one of them.
fn renaming(items: &[Token]) -> Vec<&str> {
    let starts = (0..items.len()).filter(|&i| says(items, i, &["macro_rules", "!"]) && i + 3 < items.len());
    let writes = |i: usize| {
        let body = i + 3..closing(items, i + 3);
        body.clone().any(|j| items[j].is_in(&["type", "as"]) && is(items, j + 1, "$"))
            || body.clone().any(|j| j > i + 4 && items[j].is("!") && items[j - 1].is_word())
    };
    starts.filter(|&i| writes(i)).map(|i| word(&items[i + 2])).collect()
}

fn is_of_std(name: &str) -> bool {
    // Read once: this is asked for every lost trait of a large project.
    static TRAITS: std::sync::OnceLock<BTreeSet<&'static str>> = std::sync::OnceLock::new();
    TRAITS.get_or_init(|| OF_STD.lines().filter_map(|line| line.split_once(' ')).map(|(of, _)| of).collect()).contains(name)
}

/// Where the name of the type is that this `derive` is for, if that type has parameters. Without any, it needs nothing of others.
fn derived_for(items: &[Token], at: usize) -> Option<usize> {
    let kind = (closing(items, at + 1)..items.len()).find(|&i| items[i].is_in(&["struct", "enum", "union"]))?;
    Some(kind + 1).filter(|&i| i < items.len())
}

/// Whether the macro around the impl at `at` can be given the name of a lost trait.
fn can_be_given(calls: &Calls, items: &[Token], at: usize, end: usize, gone: &Gone) -> bool {
    let around = (0..at).filter(|&i| says(items, i, &["macro_rules", "!"]) && i + 3 < items.len() && closing(items, i + 3) > at);
    // Another crate can call an exported one. The words before a macro include its attributes.
    let is_exported = |i: usize| items[..i].iter().rev().take_while(|t| !t.is_in(&[";", "}"])).any(|t| t.is("macro_export"));
    // `[<As $name>]` puts a name together.
    let is_glued = (at..end).any(|i| items[i].is("[") && is(items, i + 1, "<"));
    let around: Vec<usize> = around.collect();
    if around.is_empty() || is_glued || around.into_iter().any(is_exported) || gone.iter().any(|(name, ..)| name == "$") {
        return true;
    }
    let words = calls.given(items, at);
    gone.iter().any(|(name, ..)| words.contains(name))
}

/// The types that lack the trait of this impl once others lack what is `gone`. `None` if it needs none of that.
fn lacking(
    items: &[Token],
    at: usize,
    end: usize,
    head: &Header,
    gone: &Gone,
    given: &Given,
    is_filled_with_lost: &dyn Fn() -> bool,
) -> Option<BTreeSet<String>> {
    let of = given.type_at(items, head.type_at, head.bounds, &head.generic);
    let is_plain =
        |name: &str| items[head.type_at..head.bounds].iter().filter(|t| !t.is_in(&["&", "&&", "mut"]) && !t.text.starts_with('\'')).map(word).eq([name]);
    let (mut subject, mut is_bound, mut found) = ("", false, None);
    for i in at + 1..end {
        if i == head.trait_at || i == head.type_at {
            is_bound = false;
        }
        if items[i].is(":") {
            // `T::Item: Own` is about something else than `T`.
            (subject, is_bound) = (if is(items, i.saturating_sub(2), "::") { "" } else { word(&items[i - 1]) }, true);
        } else if items[i].is("where") {
            is_bound = true;
        }
        if !is_bound {
            continue;
        }
        let types = found.get_or_insert_with(BTreeSet::new);
        // In a macro, `T: $of` can be any that its calls give.
        if items[i].is("$") && is_filled_with_lost() {
            types.insert(ANY.to_string());
        }
        let gets = if is(items, i + 1, "<") { given.type_at(items, i + 2, end, &head.generic) } else { ANY.to_string() };
        for (_, by, with) in lost(gone, word(&items[i])) {
            if by == DYN || NO_SIZE.contains(&by.as_str()) && !given.types.contains(by) {
                continue;
            }
            if gets == ANY || with == ANY || gets == *with {
                let is_itself = head.generic.contains(subject) && is_plain(subject);
                let own = word(&items[i]);
                let is_own = (of_trait(&given.others, own).next().is_some() || of_trait(&given.methods, own).next().is_some()) && !is_of_std(own);
                if of == ANY && is_itself && !is_own {
                    types.insert(AROUND.to_string());
                }
                types.insert(if of != ANY {
                    of.clone()
                } else if is_itself {
                    by.clone()
                } else {
                    ANY.to_string()
                });
            }
        }
    }
    found.filter(|types| !types.is_empty())
}

/// Types of `std` that any code can name.
const COMMON: [&str; 4] = ["String", "Vec", "Arc", "Rc"];
/// What stands before a name that can have `<T>` after it.
const PARAMS: [&str; 6] = ["fn", "struct", "enum", "union", "trait", "type"];

/// In place of a type in `Gone`: a number that a function takes could turn into another type, if it has this trait as a bound.
const NUMBER: &str = "5";
/// In place of a type in `Needed`: a function, and no method.
const FUNCTION: &str = "()";

/// Methods, each with the type that lost it, or with `ANY`, `AROUND` or `$` if it can be another.
pub type Needed = BTreeSet<(String, String)>;

/// Add to `gone` each trait that a type can lack without those that it has, and give the methods whose calls could then mean another.
pub fn needing(files: &[&[Token]], gone: &mut Gone, of: &Given) -> Needed {
    let calls = Calls::new(files);
    let mut found = BTreeSet::new();
    let of_any = |name: String| (ANY.to_string(), name);
    let any = |name: &str| (name.to_string(), ANY.to_string(), ANY.to_string());
    // The traits that have a method of each name, made when it is first asked for. Reading all methods for each lost trait took minutes.
    let by_method = std::cell::OnceCell::new();
    let traits_of = || {
        by_method.get_or_init(|| {
            let mut found: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
            of.methods.iter().for_each(|(each, method)| found.entry(method.as_str()).or_default().push(each.as_str()));
            found
        })
    };
    let mut has_to_string = None;
    for (by, each, _) in gone.iter() {
        if NO_SIZE.contains(&each.as_str()) {
            let names = of_trait(&of.methods, by).chain(of_trait(&of.others, by));
            found.extend(names.filter(|name| of.has_other_trait(each, name, by, traits_of())).map(|name| (each.clone(), name.clone())));
        } else if each == DYN && *has_to_string.get_or_insert_with(|| of.traits.iter().any(|by| of.methods.contains(&(by.clone(), "to_string".to_string())))) {
            found.insert(of_any("to_string".to_string()));
        }
    }
    // The few places that matter, found once: the rounds below would read every word of a large project again and again.
    let is_spot = |items: &[Token], at: usize| items[at].is("as") && at > 0 || items[at].is("impl") || says(items, at, &["derive", "("]);
    let spots: Vec<Vec<usize>> = files.iter().map(|items| (0..items.len()).filter(|&at| is_spot(items, at)).collect()).collect();
    loop {
        let before = gone.len();
        for (items, spots) in files.iter().zip(&spots) {
            for &at in spots {
                if items[at].is("as") && at > 0 {
                    let Some(name) = items.get(at + 1).filter(|t| t.is_word() && !t.is("_")).map(|t| word(t).to_string()) else { continue };
                    let same: Vec<_> = lost(gone, word(&items[at - 1])).map(|(_, by, with)| (name.clone(), by.clone(), with.clone())).collect();
                    gone.extend(same);
                } else if items[at].is("impl") {
                    let Some(block) = body_or_end(items, at).filter(|&b| items[b].is("{")) else { continue };
                    let head = header(items, at, block);
                    let Some(types) = lacking(items, at, block, &head, gone, of, &|| can_be_given(&calls, items, at, block, gone)) else { continue };
                    // A macro can be given the name of the trait or of a method.
                    let is_given = |i: usize| items[i].is("$") && (items[i - 1].is_in(&["fn", "const", ">", "impl", "::"]));
                    let is_filled = head.of_trait.is_some_and(|by| of.methods.contains(&(by.to_string(), "$".to_string())));
                    let words = if is_filled || (at + 1..closing(items, block)).any(is_given) { calls.given(items, at) } else { BTreeSet::new() };
                    if !words.is_empty() {
                        let is_one = |by: &str| Some(by) == head.of_trait || words.contains(by) || by == "$";
                        found.extend(of.methods.iter().filter(|(by, _)| is_one(by)).map(|(_, name)| of_any(name.clone())));
                        found.extend(methods(items, block).chain(all_of(items, block)).map(of_any));
                        gone.extend(of.methods.iter().filter(|(by, _)| words.contains(by)).map(|(by, _)| any(by)));
                        gone.extend(head.of_trait.map(any));
                        found.extend(words.into_iter().map(of_any));
                        continue;
                    }
                    let mut names: BTreeSet<String> = methods(items, block).collect();
                    names.extend(all_of(items, block));
                    if let Some(by) = head.of_trait {
                        names.extend(of_trait(&of.methods, by).chain(of_trait(&of.others, by)).cloned());
                    }
                    for each in &types {
                        let lost = names.iter().filter(|name| of.reaches(each, name) && of.has_another(each, name, head.of_trait));
                        found.extend(lost.map(|name| (each.clone(), name.clone())));
                    }
                    if let Some(name) = head.of_trait {
                        // Without `impl<T: Own> Sel<i32> for T`, the 5 in `run(a, 5)` could be what another impl of `Sel` takes.
                        let gets = &items[head.trait_at..head.type_at];
                        if gets.iter().any(|t| t.is("$") || t.is_in(&FALLBACK) || t.is_word() && of.aliases.contains(word(t))) {
                            gone.insert((name.to_string(), NUMBER.to_string(), ANY.to_string()));
                        }
                        gone.extend(types.into_iter().map(|each| (name.to_string(), each, ANY.to_string())));
                    }
                } else if says(items, at, &["derive", "("]) {
                    // `#[derive(Default)] struct W<T>(T);` needs it of `T`.
                    let Some(name) = derived_for(items, at).filter(|&i| is(items, i + 1, "<")) else { continue };
                    let each = if of.aliases.contains(word(&items[name])) { ANY } else { word(&items[name]) };
                    for by in items[at + 2..closing(items, at + 1)].iter().map(word) {
                        if lost(gone, by).next().is_some() {
                            let methods = of_trait(&of.methods, by);
                            found.extend(
                                methods
                                    .filter(|name| of.reaches(each, name) && of.has_another(each, name, Some(by)))
                                    .map(|name| (each.to_string(), name.clone())),
                            );
                            gone.insert((by.to_string(), each.to_string(), ANY.to_string()));
                        }
                    }
                }
            }
        }
        if gone.len() == before {
            let bounds: BTreeSet<&str> = gone.iter().filter(|(_, by, _)| by == NUMBER).map(|(name, ..)| name.as_str()).collect();
            let mut more = vec![];
            for items in files.iter().filter(|_| !bounds.is_empty()) {
                let mut around = 0; // the end of the impl or trait here
                for at in (0..items.len()).filter(|&at| items[at].is_in(&["fn", "impl", "trait"])) {
                    let end = body_or_end(items, at).unwrap_or(items.len());
                    if !items[at].is("fn") && is(items, end, "{") {
                        around = around.max(closing(items, end));
                    }
                    // `Sel<S>`. Without the `<`, no number can decide which one it is.
                    if !(at..end).any(|i| items[i].is_word() && is(items, i + 1, "<") && bounds.contains(word(&items[i]))) {
                        continue;
                    }
                    if items[at].is("fn") {
                        let by = if at < around { ANY } else { FUNCTION };
                        found.extend(items.get(at + 1).map(|t| (by.to_string(), word(t).to_string())));
                    } else if items[at].is("trait") && !bounds.contains(word(&items[at + 1])) {
                        more.push((word(&items[at + 1]).to_string(), NUMBER.to_string(), ANY.to_string()));
                    } else if is(items, end, "{") && items[at..end].iter().any(|t| t.is("<") || t.is(":")) {
                        found.extend(methods(items, end).chain(all_of(items, end)).map(of_any));
                    }
                }
            }
            if more.is_empty() {
                return found;
            }
            gone.extend(more);
        }
    }
}
