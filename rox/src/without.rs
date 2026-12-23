//! Leave out of a crate what Rattle can't read, and all that needs it, so that the rest can still be checked.
//! That is another crate, or an item of this one.
//!
//! What is left has to mean what it meant before. So we follow names. A name is lost if it comes from the missing
//! crate, if Rattle refuses its item, or if its item needs a lost name. An item that needs one is cut, and a function whose body alone needs one
//! keeps its header and is set aside. We compare words and not meanings, so we lose too much rather than too little.
//! Where a name could be lost without a word that shows it, such as in `use other::*`, we stop.

use crate::roxify::only_impls;
use crate::source::{Kind, Text, Token, body_or_end, closing, get, tokens};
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
}

pub type Cuts = Vec<(String, Vec<(usize, usize)>)>;

#[derive(Debug, Default)]
pub struct Found {
    pub lost: Lost,
    /// For each file, the start and end of what is left out.
    pub cuts: Cuts,
    /// The file and the offset of the name of each function whose body is lost.
    pub asides: BTreeSet<(String, usize)>,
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
    /// Whether any word from `start` up to `end` is lost.
    fn in_any(&self, items: &[Token], start: usize, end: usize) -> bool {
        (start..end.min(items.len())).any(|i| match items[i].kind {
            Kind::Word => {
                let word = word(&items[i]);
                self.names.contains(word) || self.methods.contains(word) && i > 0 && items[i - 1].is_in(&[".", "::"])
            }
            // A name in a format string.
            Kind::Text | Kind::Raw => items[i].text.contains('{') && self.names.iter().any(|name| items[i].text.contains(name.as_str())),
            _ => false,
        })
    }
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
    lost.names.extend(missing.iter().map(|(name, _)| name.clone()));
    let read: Vec<(&str, Vec<Token>)> = files.iter().map(|(name, text)| (*name, tokens(text))).collect();
    let own = own_traits(&read);
    // An impl of a trait that goes does no harm to its type. So an impl takes its type along only once all else is settled.
    let mut settled = false;
    loop {
        let size = (lost.names.len(), lost.methods.len());
        let mut cuts = Cuts::new();
        let mut asides = BTreeSet::new();
        for (name, items) in &read {
            let mut walk = Walk { file: name, items, missing, known: &known, refused, own: &own, settled, lost, cuts: vec![], asides: vec![] };
            walk.all(split(items, 0, items.len()), None)?;
            cuts.push((name.to_string(), walk.cuts));
            asides.extend(walk.asides.into_iter().map(|at| (name.to_string(), at)));
            lost = walk.lost;
        }
        let same = size == (lost.names.len(), lost.methods.len());
        if same && settled {
            return Ok(Found { lost, cuts, asides });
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
    settled: bool,
    lost: Lost,
    cuts: Vec<(usize, usize)>,
    asides: Vec<usize>,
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

    fn loses(&self, start: usize, end: usize) -> bool {
        self.lost.in_any(self.items, start, end)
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
        if owner.is_some() { &mut self.lost.methods } else { &mut self.lost.names }.insert(name);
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
            gone = self.all(split(items, block + 1, item.end), Some(if split_at.is_some() { "trait" } else { "type" }))?;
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
            if path.iter().any(|word| self.lost.names.contains(*word))
                || !self.refuses(item.first, item.end + 1) && path.last().is_some_and(|last| BY_ARGUMENT.contains(last))
            {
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
                        if part.path.iter().any(|t| self.lost.names.contains(word(t))) {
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
                    self.lost.methods.extend(methods.iter().cloned());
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
                    self.lost.names.extend(names.map(|t| word(t).to_string()));
                }
            } else if !words.iter().any(|w| self.lost.names.contains(*w)) {
                continue;
            }
            going.push((part.start, part.end));
            if !["_", "*", "self"].contains(&part.name) {
                self.lost.names.insert(part.name.to_string());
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
