//! Leave out of a crate what Rattle can't read, and all that needs it, so that the rest can still be checked.
//! That is another crate, or an item of this one.
//!
//! What is left has to mean what it meant before. So we follow names. A name is lost if it comes from the missing
//! crate, if Rattle refuses its item, or if its item needs a lost name. An item that needs one is cut, and a function whose body alone needs one
//! keeps its header and is set aside. We compare words and not meanings, so we lose too much rather than too little.
//! Where a name could be lost without a word that shows it, such as in `use other::*`, we stop.

use crate::roxify::only_impls;
use crate::source::{Kind, Text, Token, body_or_end, closing, get, tokens};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

const ITEMS: [&str; 13] = ["fn", "mod", "struct", "enum", "union", "use", "impl", "static", "const", "trait", "type", "macro_rules", "extern"];
const BEFORE: [&str; 8] = ["pub", "unsafe", "async", "default", "extern", "const", "crate", "safe"];
#[rustfmt::skip]
const KNOWN: [&str; 37] = [
    "allow", "automatically_derived", "cfg", "cfg_attr", "cold", "default", "deny", "deprecated", "derive", "doc", "expect", "export_name", "forbid",
    "global_allocator", "ignore", "inline", "link", "link_name", "link_section", "macro_export", "macro_use", "must_use", "no_mangle", "non_exhaustive",
    "panic_handler", "path", "repr", "rustfmt", "clippy", "diagnostic", "miri", "should_panic", "target_feature", "test", "track_caller", "unsafe", "warn",
];
/// Derives known to write only an impl of their own trait. Another could write methods that nothing here names.
const ONLY_THEIR_TRAIT: [&str; 2] = ["Serialize", "Deserialize"];
/// Another type's value has to be there for one of these to matter, and then a lost name shows it.
const BY_ARGUMENT: [&str; 2] = ["From", "TryFrom"];
/// Traits whose operators look for the exact types on both sides, and the methods that could find another impl.
/// Without the impl, `a == b` has no meaning, unless `b` turns into another type by itself. See `stays_itself`.
const COMPARES: [(&str, &[&str]); 2] = [("PartialEq", &["eq", "ne"]), ("PartialOrd", &["partial_cmp", "lt", "le", "gt", "ge"])];
/// Traits that only a call of these methods could take from another type. Whatever else needs the impl has no meaning without it.
const BY_METHOD: [(&str, &[&str]); 4] =
    [("IntoIterator", &["into_iter"]), ("FromIterator", &["from_iter"]), ("Extend", &["extend"]), ("Default", &["default"])];
/// What a bare number is if nothing else decides. Without an impl for these, it could become what another impl is for.
const FALLBACK: [&str; 2] = ["i32", "f64"];

/// Modules of `std` that have no traits. A name from one can be lost like one of a missing crate. A lost trait could change what a call means.
const NO_TRAITS: [&str; 12] = ["arch", "cell", "collections", "env", "ffi", "fs", "path", "process", "rc", "sync", "thread", "time"];
/// How the names in `core::arch::x86_64` begin. `use core::arch::x86_64::*` brings them in. If one is not listed here, Rattle refuses what uses it.
const PROCESSOR: [&str; 12] = ["_mm", "__m", "_MM", "__cpuid", "Cpuid", "_popcnt", "_lzcnt", "_tzcnt", "_bl", "_pext", "_pdep", "_xgetbv"];
/// The exceptions, here or to come.
const YET_TRAITS: [&str; 1] = ["Termination"];

/// Something needs the missing crate in a way that we can't cut.
#[derive(Debug, PartialEq)]
pub struct Stop {
    pub file: String,
    pub offset: usize,
    pub why: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lost {
    pub names: BTreeSet<String>,
    /// These count only after a `.` or a `::`.
    pub methods: BTreeSet<String>,
    /// A type's own methods, by its name. `Other::new` can't mean one of them.
    pub own_methods: BTreeSet<(String, String)>,
    /// What each file loses only for itself, since it imports it and doesn't pass it on.
    pub imports: BTreeMap<String, Imports>,
    /// What the crates that this one uses have lost, by the name that it has for each. That counts only in a path from there.
    pub outside: BTreeMap<String, BTreeSet<String>>,
    /// Names that are only lost to other crates, since we can't see how those use them.
    pub for_others: BTreeSet<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Imports {
    pub names: BTreeSet<String>,
    /// The methods of the traits that it imports. Other files can't call them.
    pub methods: BTreeSet<String>,
}

pub type Cuts = Vec<(String, Vec<(usize, usize)>)>;

#[derive(Debug, Default)]
pub struct Found {
    pub lost: Lost,
    /// For each file, the start and end of what is left out.
    pub cuts: Cuts,
    /// The file and the offset of the name of each function whose body is lost.
    pub asides: BTreeSet<(String, usize)>,
    /// The lost words that made something go, by file and offset.
    pub words: BTreeMap<(String, usize), String>,
}

/// One item, by the indices of its tokens.
#[derive(Default)]
struct Item {
    first: usize,
    attributes: Vec<(usize, usize)>,
    /// Where it begins, after its attributes.
    start: usize,
    /// The word that says what it is.
    at: usize,
    kind: &'static str,
    name: Option<usize>,
    block: Option<usize>,
    end: usize,
}

fn is(items: &[Token], at: usize, text: &str) -> bool {
    items.get(at).is_some_and(|t| t.is(text))
}

impl Item {
    fn new(items: &[Token], mut at: usize, stop: usize) -> Item {
        let mut item = Item { first: at, ..Item::default() };
        while at < stop && is(items, at, "#") {
            let of_file = is(items, at + 1, "!");
            let end = closing(items, at + 1 + usize::from(of_file));
            if of_file {
                item.first = end + 1;
            } else {
                item.attributes.push((at, end));
            }
            at = end + 1;
        }
        item.start = at;
        while at < stop && (items[at].is_in(&BEFORE) || items[at].kind == Kind::Text || items[at].is("(")) {
            let following = if at + 1 < stop { items[at + 1].text.as_str() } else { "" };
            if items[at].is("(") {
                at = closing(items, at);
            } else if items[at].is("extern") && following == "crate" || items[at].is("const") && !["fn", "unsafe", "async", "extern"].contains(&following) {
                break;
            }
            at += 1;
        }
        item.at = at;
        if at >= stop {
            item.end = stop.saturating_sub(1);
            return item;
        }
        let is_call = at + 1 < stop && is(items, at + 1, "!");
        item.kind = ITEMS.into_iter().find(|k| items[at].is(k)).unwrap_or(if is_call { "call" } else { "other" });
        item.name = Some(if item.kind == "macro_rules" { at + 2 } else { at + 1 }).filter(|&n| n < stop && (item.kind == "macro_rules" || items[n].is_word()));
        let mut end = at;
        if ["use", "static", "const", "type", "extern"].contains(&item.kind) {
            while end < stop && !items[end].is(";") {
                end = if items[end].is_in(&["(", "[", "{"]) { closing(items, end) } else { end } + 1;
            }
        } else {
            end = body_or_end(items, at).filter(|&end| end < stop).unwrap_or(stop - 1);
            if item.kind == "call" && !items[end].is("{") {
                end = (at..end).find(|&i| items[i].is("{")).unwrap_or(end);
            }
            if items[end].is("{") {
                item.block = Some(end);
                end = closing(items, end);
                if ["call", "macro_rules"].contains(&item.kind) && end + 1 < stop && items[end + 1].is(";") {
                    end += 1;
                }
            }
        }
        item.end = end.min(stop - 1);
        item
    }
}

fn split(items: &[Token], mut at: usize, stop: usize) -> Vec<Item> {
    let mut found = vec![];
    while at < stop {
        let item = Item::new(items, at, stop);
        at = item.end.max(at) + 1;
        found.push(item);
    }
    found
}

fn word(token: &Token) -> &str {
    token.text.strip_prefix("r#").unwrap_or(&token.text)
}

fn is_upper(text: &str) -> bool {
    text.starts_with(char::is_uppercase)
}

impl Lost {
    fn size(&self) -> usize {
        let imports: usize = self.imports.values().map(|each| each.names.len() + each.methods.len()).sum();
        self.names.len() + self.methods.len() + self.own_methods.len() + self.for_others.len() + imports
    }

    /// What another crate that uses this one has to know.
    pub fn passed_on(&self) -> Lost {
        let names = self.names.union(&self.for_others).cloned().collect();
        Lost { names, methods: self.methods.clone(), own_methods: self.own_methods.clone(), ..Lost::default() }
    }

    /// Follow each `use` of another crate that has lost something. Its modules lead there too.
    fn follow(&mut self, read: &[(&str, Vec<Token>)]) {
        loop {
            let size = (self.outside.len(), self.outside.values().map(BTreeSet::len).sum::<usize>(), self.names.len());
            for (_, items) in read {
                for at in 0..items.len() {
                    let end = || (at..items.len()).find(|&i| items[i].is(";")).unwrap_or(items.len());
                    if items[at].is("use") {
                        for part in parts(items, at + 1, end()) {
                            self.follow_path(&part.path.iter().filter(|t| t.is_word()).map(|t| word(t)).collect::<Vec<_>>(), part.name);
                        }
                    } else if at > 0 && items[at].is("crate") && items[at - 1].is("extern") {
                        let words: Vec<&str> = items[at + 1..end().max(at + 1)].iter().map(word).collect();
                        // With `macro_use`, its macros need no path.
                        self.follow_path(&words, "*");
                        self.follow_path(&words, words.last().unwrap_or(&""));
                    }
                }
            }
            if size == (self.outside.len(), self.outside.values().map(BTreeSet::len).sum::<usize>(), self.names.len()) {
                return;
            }
        }
    }

    fn follow_path(&mut self, words: &[&str], name: &str) {
        for (at, first) in words.iter().enumerate() {
            let Some(gone) = self.outside.get(*first).cloned() else { continue };
            self.names.extend(words[at + 1..].iter().filter(|w| gone.contains(**w)).map(|w| w.to_string()));
            let name = if name == "self" { words.iter().rev().find(|w| **w != "self").unwrap_or(&name) } else { name };
            if name == "*" {
                self.names.extend(gone);
            } else if !is_upper(name) && name != "_" {
                self.outside.entry(name.to_string()).or_default().extend(gone);
            }
        }
    }
}

const STD: [&str; 3] = ["std", "core", "alloc"];

/// What the words of a crate's files say about how its names meet.
#[derive(Default)]
struct Paths {
    modules: BTreeSet<String>,
    /// Names that can stand for another type, from `type A = B` and `use B as A`.
    aliases: BTreeSet<String>,
    /// Files that import all of another module of this crate, and so perhaps what that imports.
    take_all: BTreeSet<String>,
    /// What an impl of another trait can depend on.
    bounds: BTreeSet<String>,
    /// Traits that have a function.
    can_do: BTreeSet<String>,
}

/// The words of each impl's header, without the trait that it is of.
fn bounds(items: &[Token]) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for at in (0..items.len()).filter(|&i| items[i].is("impl")) {
        let end = (at..items.len()).find(|&i| items[i].is_in(&["{", ";"])).unwrap_or(items.len());
        let split = (at..end).find(|&i| items[i].is("for") && !is(items, i + 1, "<"));
        let mut depth = 0;
        let mut of = None;
        for i in split.into_iter().flat_map(|split| at + 1..split) {
            depth += i32::from(items[i].is("<")) - i32::from(items[i].is(">") && !items[i - 1].is("-"));
            of = if depth == 0 && items[i].is_word() { Some(word(&items[i])) } else { of };
        }
        found.extend(items[at..end].iter().filter(|t| t.is_word() && Some(word(t)) != of).map(|t| word(t).to_string()));
    }
    found
}

impl Paths {
    fn new(read: &[(&str, Vec<Token>)]) -> Paths {
        let mut found = Paths::default();
        let after = |items: &[Token], kind: &str| {
            let named = items.windows(2).filter(|pair| pair[0].is(kind) && pair[1].is_word());
            named.map(|pair| word(&pair[1]).to_string()).collect::<Vec<_>>()
        };
        for (_, items) in read {
            found.bounds.extend(bounds(items));
            for i in (0..items.len().saturating_sub(1)).filter(|&i| items[i].is("trait")) {
                let of = Item::new(items, i, items.len());
                // A macro in there could write one.
                if items[of.block.unwrap_or(of.end)..of.end].iter().any(|t| t.is("fn") || t.is("!")) {
                    found.can_do.insert(word(&items[i + 1]).to_string());
                }
            }
            found.modules.extend(after(items, "mod"));
            found.aliases.extend([after(items, "type"), after(items, "as")].concat());
        }
        for (name, items) in read {
            for at in (0..items.len()).filter(|&i| items[i].is("use")) {
                let end = (at..items.len()).find(|&i| items[i].is(";")).unwrap_or(items.len());
                let own = |part: &Part| part.path.iter().find(|t| t.is_word()).is_some_and(|t| found.is_own(word(t)));
                if parts(items, at + 1, end).iter().any(|part| part.name == "*" && own(part)) {
                    found.take_all.insert(name.to_string());
                }
            }
        }
        found
    }

    fn is_own(&self, head: &str) -> bool {
        ["crate", "self", "super"].contains(&head) || self.modules.contains(head)
    }
}

/// The words before this one in its path.
fn before_in_path(items: &[Token], mut at: usize) -> Vec<&str> {
    let mut found = vec![];
    while at > 1 && items[at - 1].is("::") && items[at - 2].is_word() {
        at -= 2;
        found.push(word(&items[at]));
    }
    found
}

/// The names in a format string's braces, as in `{name}`, `{name:?}` and `{:width$}`. If the text has escapes, any word in braces.
fn in_format(text: &str) -> impl Iterator<Item = &str> {
    let inside = text.split('{').skip(1).map(|part| part.split('}').next().unwrap_or(part));
    inside.flat_map(|part| part.split(|c: char| !c.is_alphanumeric() && c != '_')).filter(|name| !name.is_empty())
}

/// A part of a `use`, with its start, its end, the name that it brings, or `*`, and the tokens of its path.
struct Part<'a> {
    start: usize,
    end: usize,
    name: &'a str,
    path: Vec<&'a Token>,
}

fn parts(items: &[Token], start: usize, end: usize) -> Vec<Part<'_>> {
    let (mut found, mut at) = (vec![], start);
    while at < end {
        let mut stop = at;
        while stop < end && !items[stop].is(",") {
            stop = if items[stop].is("{") { closing(items, stop) } else { stop } + 1;
        }
        if let Some(group) = (at..stop).find(|&i| items[i].is("{")) {
            for part in parts(items, group + 1, closing(items, group)) {
                let name = if part.name == "self" && group > 1 { &items[group - 2].text } else { part.name };
                found.push(Part { name, path: items[at..group].iter().chain(part.path).collect(), ..part });
            }
        } else if stop > at {
            found.push(Part { start: at, end: stop, name: word(&items[stop - 1]), path: items[at..stop].iter().collect() });
        }
        at = stop + 1;
    }
    found
}

/// The names of all items in a crate's files, and the methods of each trait.
#[derive(Default)]
struct Names {
    items: BTreeSet<String>,
    methods: BTreeMap<String, BTreeSet<String>>,
}

fn names(sources: &[Text]) -> Names {
    let mut found = Names::default();
    for text in sources {
        let items = tokens(text);
        for i in 0..items.len().saturating_sub(1) {
            let following = word(&items[i + 1]).to_string();
            if items[i].is_in(&["struct", "enum", "union", "type", "fn", "const", "static", "mod", "as"]) {
                found.items.insert(following);
            } else if items[i].is("pub") && items[i + 1].is("use") {
                // What it passes on from `std` is no trait either, if it comes from a module without any.
                let end = (i..items.len()).find(|&at| items[at].is(";")).unwrap_or(items.len());
                let parts = parts(&items, i + 2, end);
                let is_plain = |part: &&Part| {
                    let words: Vec<&str> = part.path.iter().filter(|t| t.is_word()).map(|t| word(t)).collect();
                    matches!(words[..], ["std" | "core" | "alloc", module, name] if NO_TRAITS.contains(&module) && !YET_TRAITS.contains(&name))
                };
                found.items.extend(parts.iter().filter(is_plain).map(|part| part.name.to_string()));
            } else if items[i].is("macro_rules") && i + 2 < items.len() {
                found.items.insert(items[i + 2].text.clone());
            } else if items[i].is("trait") && items[i + 1].is_word() {
                found.items.insert(following.clone());
                if let Some(block) = body_or_end(&items, i).filter(|&b| items[b].is("{")) {
                    let end = closing(&items, block);
                    let named = (block..end).filter(|&j| items[j].is("fn")).map(|j| word(&items[j + 1]).to_string());
                    found.methods.entry(following).or_default().extend(named);
                }
            }
        }
    }
    found
}

/// The names of all that is in a trait.
fn members(items: &[Token], item: &Item) -> BTreeSet<String> {
    let within = item.block.unwrap_or(item.end)..item.end;
    within.filter(|&i| items[i].is_in(&["fn", "type", "const"]) && items[i + 1].is_word()).map(|i| word(&items[i + 1]).to_string()).collect()
}

/// The traits of these files, each with what it has in it, if one word can only mean that trait.
fn own_traits(read: &[(&str, Vec<Token>)]) -> BTreeMap<String, BTreeSet<String>> {
    let mut found = BTreeMap::new();
    let mut twice = BTreeSet::new();
    for (_, items) in read {
        for i in (0..items.len().saturating_sub(1)).filter(|&i| items[i].is("trait") && items[i + 1].is_word()) {
            let name = word(&items[i + 1]).to_string();
            if found.insert(name.clone(), members(items, &Item::new(items, i, items.len()))).is_some() {
                twice.insert(name);
            }
        }
    }
    // A `use` could give the same word to another trait, and `use other::*` could without saying so.
    let mut from_elsewhere = false;
    let is_module = |name: &Token| read.iter().any(|(_, items)| items.windows(2).any(|pair| pair[0].is("mod") && pair[1].is(&name.text)));
    for (_, items) in read {
        for at in (0..items.len()).filter(|&i| items[i].is("use")) {
            let end = (at..items.len()).find(|&i| items[i].is(";")).unwrap_or(items.len());
            for part in parts(items, at + 1, end) {
                let is_ours = part.path.iter().find(|t| t.is_word()).is_some_and(|t| t.is_in(&["crate", "self", "super"]) || is_module(t));
                from_elsewhere |= !is_ours && part.name == "*";
                if !is_ours || part.path.iter().any(|t| t.is("as")) {
                    twice.insert(part.name.to_string());
                }
            }
        }
    }
    found.retain(|name, _| !from_elsewhere && !twice.contains(name));
    found
}

/// The name of each missing crate, with the texts of it and all that it uses.
pub type Missing = [(String, Vec<Text>)];

/// What to leave out of `files`. `refused` has the file and offset of each place outside a body that Rattle can't read, and `before` is what the crates that we do have lost themselves.
pub fn without(files: &[(&str, &[char])], missing: &Missing, refused: &[(String, usize)], before: Lost) -> Result<Found, Stop> {
    let known = missing.iter().map(|(name, sources)| (name.clone(), names(sources))).collect();
    let mut lost = before;
    lost.imports.clear();
    lost.names.extend(missing.iter().map(|(name, _)| name.clone()));
    let read: Vec<(&str, Vec<Token>)> = files.iter().map(|(name, text)| (*name, tokens(text))).collect();
    lost.follow(&read);
    let own = own_traits(&read);
    let paths = Paths::new(&read);
    // An impl of a trait that goes does no harm to its type. So an impl takes its type along only once all else is settled.
    let mut settled = false;
    loop {
        let size = lost.size();
        let mut cuts = Cuts::new();
        let mut asides = BTreeSet::new();
        let mut words = BTreeMap::new();
        for (name, items) in &read {
            let mut walk = Walk {
                file: name,
                items,
                missing,
                known: &known,
                refused,
                own: &own,
                paths: &paths,
                of: None,
                settled,
                lost,
                cuts: vec![],
                asides: vec![],
                words: RefCell::default(),
            };
            walk.all(split(items, 0, items.len()), None)?;
            cuts.push((name.to_string(), walk.cuts));
            asides.extend(walk.asides.into_iter().map(|at| (name.to_string(), at)));
            words.extend(walk.words.into_inner().into_iter().map(|(at, word)| ((name.to_string(), at), word)));
            lost = walk.lost;
        }
        let same = size == lost.size();
        if same && settled {
            return Ok(Found { lost, cuts, asides, words });
        }
        settled = same;
    }
}

struct Walk<'a> {
    file: &'a str,
    items: &'a [Token],
    missing: &'a Missing,
    known: &'a Vec<(String, Names)>,
    refused: &'a [(String, usize)],
    own: &'a BTreeMap<String, BTreeSet<String>>,
    paths: &'a Paths,
    /// The type of the impl that we are in, if it is of no trait and has a plain name.
    of: Option<String>,
    settled: bool,
    lost: Lost,
    cuts: Vec<(usize, usize)>,
    asides: Vec<usize>,
    words: RefCell<BTreeMap<usize, String>>,
}

impl<'a> Walk<'a> {
    fn cut(&mut self, first: usize, last: usize) {
        self.cuts.push((self.items[first].start, self.items[last].end));
    }

    fn stop<T>(&self, item: &Item, why: impl Into<String>) -> Result<T, Stop> {
        Err(Stop { file: self.file.to_string(), offset: self.items[item.start].start, why: why.into() })
    }

    fn is_missing(&self, name: &str) -> bool {
        get(self.missing, name).is_some()
    }

    /// Whether any word from `start` up to `end` is lost.
    fn loses(&self, start: usize, end: usize) -> bool {
        let items = self.items;
        let lost = |i: usize| match items[i].kind {
            Kind::Word => self.loses_word(i).then(|| word(&items[i]).to_string()),
            Kind::Text | Kind::Raw => in_format(&items[i].text).find(|name| self.loses_name(name, "")).map(String::from),
            _ => None,
        };
        let found: Vec<(usize, String)> = (start..end.min(items.len())).filter_map(|i| Some((i, lost(i)?))).collect();
        // An item's own name says nothing about why it goes.
        let is_named = |i: usize| i > 0 && items[i - 1].is_in(&["fn", "struct", "enum", "union", "trait", "type", "const", "static", "mod"]);
        let first = found.iter().find(|(i, _)| !is_named(*i));
        self.words.borrow_mut().extend(first.map(|(i, word)| (items[*i].start, word.clone())));
        !found.is_empty()
    }

    /// What this file can see of what files import.
    fn imports(&self) -> impl Iterator<Item = &Imports> {
        let all = self.paths.take_all.contains(self.file);
        self.lost.imports.iter().filter(move |(file, _)| all || *file == self.file).map(|(_, each)| each)
    }

    fn loses_word(&self, i: usize) -> bool {
        let (items, name) = (self.items, word(&self.items[i]));
        let follows = |sign: &str| i > 0 && items[i - 1].is(sign);
        let path = before_in_path(items, i);
        let head = path.last().copied().unwrap_or("");
        if self.loses_name(name, head) || path.iter().any(|from| self.lost.outside.get(*from).is_some_and(|gone| gone.contains(name))) {
            return true;
        }
        if !follows(".") && !follows("::") {
            return false;
        }
        let of = if follows("::") && i > 1 { word(&items[i - 2]) } else { "" };
        if STD.contains(&head) && !is_upper(of) {
            return false; // a function in a module of `std`
        }
        // A trait's own bodies have no such type.
        let of = if of == "Self" { self.of.as_deref().unwrap_or(of) } else { of };
        let is_plain = is_upper(of) && of != "Self" && !self.paths.aliases.contains(of);
        self.lost.methods.contains(name)
            || self.imports().any(|each| each.methods.contains(name))
            || self.lost.own_methods.iter().any(|(owner, method)| method == name && (!is_plain || owner == of))
    }

    /// Whether a name is lost, in a path that starts with `head`, if that is there.
    fn loses_name(&self, name: &str, head: &str) -> bool {
        if STD.contains(&head) && !self.lost.names.contains(head) {
            return false;
        }
        self.lost.names.contains(name)
            || self.imports().any(|each| each.names.contains(name))
            || self.paths.is_own(head) && self.lost.imports.values().any(|each| each.names.contains(name))
    }

    fn loses_path(&self, path: &[&str]) -> bool {
        path.iter().any(|name| self.loses_name(name, path[0]))
    }

    /// Lose what a `use` brings. Unless it says `pub`, only its own file has that.
    fn lose_import(&mut self, item: &Item, names: &[String], methods: &BTreeSet<String>) {
        if (item.start..item.at).any(|i| self.items[i].is("pub")) {
            self.lost.names.extend(names.iter().cloned());
            self.lost.methods.extend(methods.iter().cloned());
        } else {
            let own = self.lost.imports.entry(self.file.to_string()).or_default();
            own.names.extend(names.iter().cloned());
            own.methods.extend(methods.iter().cloned());
        }
    }

    /// Whether this is a call of a macro in this file that writes nothing but impls, each for a type that is lost.
    /// Nothing that stays can use one of those.
    fn only_for_lost_types(&self, call: &Item) -> bool {
        let items = self.items;
        let name = &items[call.at].text;
        if !is(items, call.at + 1, "!") || !only_impls(&[items.to_vec()]).contains(name) {
            return false;
        }
        let rules = (0..items.len()).filter(|&i| items[i].is("macro_rules") && is(items, i + 1, "!") && items.get(i + 2).is_some_and(|t| t.text == *name));
        rules.map(|i| i + 3..closing(items, i + 3)).all(|body| {
            body.clone().filter(|&i| items[i].is("impl")).all(|i| {
                let header = i..(i..body.end).find(|&at| items[at].is("{")).unwrap_or(body.end);
                let bounds = header.clone().find(|&at| items[at].is("where")).unwrap_or(header.end);
                header.clone().find(|&at| items[at].is("for") && !is(items, at + 1, "<")).is_some_and(|of| self.loses(of + 1, bounds))
            })
        })
    }

    /// Whether a value of the type at this token never turns into another type by itself, as a reference or a `Box` can.
    fn stays_itself(&self, at: usize) -> bool {
        let named = |kind: &str| (1..self.items.len()).any(|i| self.items[i - 1].is(kind) && self.items[i].text == self.items[at].text);
        self.items[at].is_in(&["[", "str", "String", "Vec"]) || named("struct") || named("enum")
    }

    /// Whether Rattle refuses a place from the token `start` up to `end`.
    fn refuses(&self, start: usize, end: usize) -> bool {
        let within = self.items[start].start..self.items.get(end).map_or(usize::MAX, |t| t.start);
        self.refused.iter().any(|(file, at)| file == self.file && within.contains(at))
    }

    /// Lose an item's own name, and cut it.
    fn lose(&mut self, item: &Item, owner: Option<&str>) -> Result<(), Stop> {
        let Some(name) = item.name else { return self.stop(item, "Rox can't tell the name of an item here") };
        let name = word(&self.items[name]).to_string();
        if item.kind == "trait" {
            // A call that stayed could find another method of the same name.
            self.lost.methods.extend(members(self.items, item));
        }
        match (&self.of, owner) {
            (Some(of), Some("type")) => self.lost.own_methods.insert((of.clone(), name)),
            (_, Some(_)) => self.lost.methods.insert(name),
            (_, None) => self.lost.names.insert(name),
        };
        self.cut(item.first, item.end);
        Ok(())
    }

    /// `owner` is the impl that these items are in: `trait`, `type` or None. Returns whether all of it has to go.
    fn all(&mut self, inside: Vec<Item>, owner: Option<&str>) -> Result<bool, Stop> {
        let items = self.items;
        for item in &inside {
            match item.kind {
                "" => continue,
                "use" => {
                    self.a_use(item)?;
                    continue;
                }
                "extern" if is(items, item.at + 1, "crate") => {
                    if items.get(item.at + 2).is_some_and(|t| self.is_missing(word(t))) {
                        self.lost.names.insert(word(&items[item.end - 1]).to_string());
                        self.cut(item.first, item.end);
                    }
                    continue;
                }
                "macro_rules" => {
                    if let Some(name) = item.name.filter(|_| self.loses(item.at, item.end + 1)) {
                        self.lost.names.insert(items[name].text.clone());
                    }
                    continue;
                }
                _ => {}
            }
            // What is in a module or an impl is looked at there, and a body has its own way out.
            let own_end = if ["mod", "impl", "fn"].contains(&item.kind) { item.block.unwrap_or(item.end) } else { item.end + 1 };
            let gone = self.attributes(item) | self.refuses(item.first, own_end);
            match item.kind {
                "call" | "other" => {
                    if (gone || self.loses(item.start, item.end + 1)) && self.only_for_lost_types(item) {
                        self.cut(item.first, item.end);
                    } else if gone || self.loses(item.start, item.end + 1) {
                        return self.stop(item, "a macro here writes items with it");
                    }
                }
                "mod" => {
                    if gone {
                        return self.stop(item, "an attribute here changes a whole module");
                    }
                    if let Some(block) = item.block {
                        self.all(split(items, block + 1, item.end), None)?;
                    }
                }
                "fn" => {
                    if gone || self.loses(item.at, item.block.unwrap_or(item.end)) {
                        if owner == Some("trait") {
                            return Ok(true);
                        }
                        self.lose(item, owner)?;
                    } else if let (Some(block), Some(name)) = (item.block, item.name)
                        && self.loses(block, item.end)
                    {
                        self.asides.push(items[name].start);
                    }
                }
                "impl" => self.an_impl(item, gone)?,
                "trait" if item.block.is_some() => {
                    let block = item.block.unwrap_or(item.end);
                    // A default body can be set aside, as any other.
                    let defaults: Vec<(usize, usize, usize)> = split(items, block + 1, item.end)
                        .iter()
                        .filter(|each| each.kind == "fn")
                        .filter_map(|each| Some((each.block?, each.end, each.name?)))
                        .collect();
                    let in_default = |i: usize| defaults.iter().any(|(from, to, _)| *from <= i && i <= *to);
                    if gone || (item.start..item.end + 1).any(|i| !in_default(i) && self.loses(i, i + 1)) {
                        self.lose(item, owner)?;
                    } else {
                        let lost = defaults.iter().filter(|(from, to, _)| self.loses(*from, *to));
                        let names: Vec<usize> = lost.map(|(_, _, name)| items[*name].start).collect();
                        self.asides.extend(names);
                    }
                }
                "extern" => {
                    if gone || self.loses(item.start, item.end + 1) {
                        return self.stop(item, "a block of foreign functions needs it");
                    }
                }
                _ => {
                    let is_cut = |i: usize| self.cuts.iter().any(|(start, end)| *start <= items[i].start && items[i].start < *end);
                    if gone || (item.start..item.end + 1).any(|i| self.loses(i, i + 1) && !is_cut(i)) {
                        if owner == Some("trait") {
                            return Ok(true);
                        }
                        self.lose(item, owner)?;
                    }
                }
            }
        }
        Ok(false)
    }

    fn an_impl(&mut self, item: &Item, mut gone: bool) -> Result<(), Stop> {
        let items = self.items;
        let Some(block) = item.block else { return self.stop(item, "Rox can't read an impl here") };
        let header = item.at + 1..block;
        let split_at = header.clone().find(|&i| items[i].is("for") && !is(items, i + 1, "<"));
        let bounds = header.clone().find(|&i| items[i].is("where")).unwrap_or(block);
        let turn = |i: usize| i32::from(items[i].is("<")) - i32::from(items[i].is(">"));
        let mut parameters = item.at; // the end of `<..>` after `impl`
        if is(items, item.at + 1, "<") {
            let mut depth = 0;
            for i in header {
                parameters = i;
                depth += turn(i);
                if depth == 0 {
                    break;
                }
            }
        }
        let generic: Vec<&str> = (item.at + 1..parameters).filter(|&i| items[i - 1].is_in(&["<", ",", "const"])).map(|i| items[i].text.as_str()).collect();
        let of = split_at.unwrap_or(parameters) + 1;
        if !gone && !self.loses(item.at, block) {
            let kept = self.cuts.len();
            // The last word of its path, as in `module::Type<T>`.
            let end = (of..bounds).find(|&i| items[i].is("<")).unwrap_or(bounds);
            let plain = (of..end).all(|i| items[i].is_word() || items[i].is("::")) && end > of && !generic.contains(&items[end - 1].text.as_str());
            self.of = (split_at.is_none() && plain).then(|| word(&items[end - 1]).to_string());
            gone = self.all(split(items, block + 1, item.end), Some(if split_at.is_some() { "trait" } else { "type" }))?;
            self.of = None;

            if !gone {
                return Ok(());
            }
            self.cuts.truncate(kept);
        }
        self.cut(item.first, item.end);
        let mut trait_path = None;
        if let Some(split_at) = split_at {
            let (mut depth, mut path) = (0, vec![]);
            for (i, token) in items.iter().enumerate().take(split_at).skip(parameters + 1) {
                depth += turn(i);
                if token.is_word() && depth == 0 {
                    path.push(word(token));
                }
            }
            if self.loses_path(&path) || !self.refuses(item.first, item.end + 1) && path.last().is_some_and(|last| BY_ARGUMENT.contains(last)) {
                return Ok(());
            }
            let is_std = |(name, _): &&(&str, &[&str])| path.last() == Some(name) && !self.own.contains_key(*name);
            let stays = |name: &str| (parameters + 1..split_at).any(|i| items[i].is(name) && is(items, i + 1, "<") && self.stays_itself(i + 2));
            let compares = COMPARES.iter().find(is_std).filter(|(name, _)| stays(name));
            if let Some((_, methods)) = compares.or(BY_METHOD.iter().find(is_std))
                && !items[item.at..block].iter().any(|t| t.is_in(&FALLBACK))
            {
                self.lost.methods.extend(methods.iter().map(|method| method.to_string()));
                return Ok(());
            }
            // A trait without methods can't change what a call means. All that needs this impl has no meaning without it.
            if let [name] = path[..]
                && self.own.contains_key(name)
                && !self.paths.can_do.contains(name)
                && !self.paths.bounds.contains(name)
                && !items[item.at..block].iter().any(|t| t.is_in(&FALLBACK))
            {
                self.lost.for_others.insert(name.to_string());
                return Ok(());
            }
            trait_path = Some(path);
        }
        if !self.settled {
            return Ok(());
        }
        // Without this impl, a call on its type could mean something else. So all that names the type goes too.
        if !self.loses(of, bounds) {
            let types = items[of..bounds.max(of)].iter().filter(|t| t.is_word() && is_upper(&t.text) && !t.is_in(&generic));
            self.lost.names.extend(types.map(|t| word(t).to_string()));
            if !self.loses(of, bounds) {
                // A trait of this crate can go instead, with all that names it or a method of it.
                let own = trait_path.as_deref().and_then(|path| if let [name] = path { self.own.get_key_value(*name) } else { None });
                let Some((name, methods)) = own else { return self.stop(item, "an impl for a built-in type needs it") };
                self.lost.names.insert(name.clone());
                self.lost.methods.extend(methods.iter().cloned());
            }
        }
        Ok(())
    }

    /// Cut what a missing derive needs. Returns whether an attribute could change the item itself.
    fn attributes(&mut self, item: &Item) -> bool {
        let items = self.items;
        let (mut gone, mut helped) = (false, false);
        let missing = self.missing;
        let is_help = |at: usize| items.get(at + 2).is_some_and(|t| get(missing, word(t)).is_some()) && !is(items, at + 3, "::");
        for &(at, end) in &item.attributes {
            match word(&items[at + 2]) {
                "derive" => {
                    for part in parts(items, at + 4, end - 1) {
                        if self.loses_path(&part.path.iter().filter(|t| t.is_word()).map(|t| word(t)).collect::<Vec<_>>()) {
                            let only_its_trait = ONLY_THEIR_TRAIT.contains(&part.name);
                            helped |= only_its_trait;
                            gone |= !only_its_trait;
                            self.cut(part.start, if part.end < end - 1 { part.end } else { part.end - 1 });
                        }
                    }
                }
                "cfg_attr" => gone |= self.loses(at + 2, end),
                other => gone |= !KNOWN.contains(&other) && !is_help(at),
            }
        }
        let mut helps: Vec<usize> = item.attributes.iter().map(|(at, _)| *at).filter(|at| is_help(*at)).collect();
        if !helped {
            return gone || !helps.is_empty();
        }
        // Then `#[serde(default)]` is only for the derive to read.
        helps.extend((item.start..item.end).filter(|&i| items[i].is("#") && is(items, i + 1, "[") && is_help(i)));
        for at in helps {
            self.cut(at, closing(items, at + 1));
        }
        gone
    }

    fn a_use(&mut self, item: &Item) -> Result<(), Stop> {
        let items = self.items;
        let parts = parts(items, item.at + 1, item.end);
        let mut going = vec![];
        for part in &parts {
            let words: Vec<&str> = part.path.iter().filter(|t| t.is_word()).map(|t| word(t)).collect();
            if let Some((known, sources)) = words.first().and_then(|first| get(self.known, first).zip(get(self.missing, first))) {
                if part.name == "*" {
                    return self.stop(item, format!("`use {}::*` could bring in any name", words[0]));
                }
                let renamed = words.len() > 2 && words[words.len() - 2] == "as";
                let source = words[words.len() - if renamed { 3 } else { 1 }];
                if let Some(methods) = known.methods.get(source) {
                    self.lose_import(item, &[], methods);
                } else if is_upper(source) && !known.items.contains(source) && !sources.is_empty() {
                    return self.stop(item, format!("Rox can't find `{source}` in `{}`", words[0]));
                }
            } else if self.refuses(part.start, part.end)
                && matches!(words[..], ["std" | "core" | "alloc", module, name, ..] if NO_TRAITS.contains(&module) && !YET_TRAITS.contains(&name) && name != "self")
                && (part.name != "*" || words[1] == "arch")
            {
                // Rattle's `std` doesn't have it.
                if part.name == "*" {
                    let names = items.iter().filter(|t| t.is_word() && PROCESSOR.iter().any(|start| t.text.starts_with(start)));
                    self.lose_import(item, &names.map(|t| word(t).to_string()).collect::<Vec<_>>(), &BTreeSet::new());
                }
            } else if words.is_empty() || !self.loses_path(&words) {
                continue;
            }
            going.push((part.start, part.end));
            if !["_", "*", "self"].contains(&part.name) {
                self.lose_import(item, &[part.name.to_string()], &BTreeSet::new());
            }
        }
        if going.len() == parts.len() && !parts.is_empty() {
            self.cut(item.first, item.end);
        } else {
            for (start, end) in going {
                self.cut(start, if is(items, end, ",") { end } else { end - 1 });
            }
        }
        Ok(())
    }
}
