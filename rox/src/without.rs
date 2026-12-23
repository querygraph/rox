//! Leave out of a crate what Rattle can't read, and all that needs it, so that the rest can still be checked.
//! That is another crate, or an item of this one.
//!
//! What is left has to mean what it meant before. So we follow names. A name is lost if it comes from the missing
//! crate, if Rattle refuses its item, or if its item needs a lost name. An item that needs one is cut, and a function whose body alone needs one
//! keeps its header and is set aside. We compare words and not meanings, so we lose too much rather than too little.
//! Where a name could be lost without a word that shows it, such as in `use other::*`, we stop.

use crate::expand::{arms, expanded};
use crate::roxify::only_impls;
use crate::source::{Kind, Text, Token, body_or_end, closing, get, tokens};
use crate::written::{brought, projected, wrappers, written};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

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
#[rustfmt::skip]
const OPERATORS: [(&str, &[&str]); 22] = [
    ("PartialEq", &["eq", "ne"]), ("PartialOrd", &["partial_cmp", "lt", "le", "gt", "ge"]),
    ("Add", &["add"]), ("Sub", &["sub"]), ("Mul", &["mul"]), ("Div", &["div"]), ("Rem", &["rem"]),
    ("BitAnd", &["bitand"]), ("BitOr", &["bitor"]), ("BitXor", &["bitxor"]), ("Shl", &["shl"]), ("Shr", &["shr"]),
    ("AddAssign", &["add_assign"]), ("SubAssign", &["sub_assign"]), ("MulAssign", &["mul_assign"]), ("DivAssign", &["div_assign"]),
    ("RemAssign", &["rem_assign"]), ("BitAndAssign", &["bitand_assign"]), ("BitOrAssign", &["bitor_assign"]),
    ("BitXorAssign", &["bitxor_assign"]), ("ShlAssign", &["shl_assign"]), ("ShrAssign", &["shr_assign"]),
];
/// Traits that only a call of these methods could take from another type. Whatever else needs the impl has no meaning without it.
const BY_METHOD: [(&str, &[&str]); 4] =
    [("IntoIterator", &["into_iter"]), ("FromIterator", &["from_iter"]), ("Extend", &["extend"]), ("Default", &["default"])];
/// Those of them that take no `self`.
const STATIC: [&str; 2] = ["from_iter", "default"];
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
    /// The methods of each trait of this crate that goes. In another crate, they count where that trait can be in scope.
    pub traits: BTreeMap<String, BTreeSet<String>>,
    /// A type's own methods, by its name. `Other::new` can't mean one of them.
    pub own_methods: BTreeSet<(String, String)>,
    /// What each file loses only for itself, since it imports it and doesn't pass it on.
    pub imports: BTreeMap<String, Imports>,
    /// What the crates that this one uses have lost, by the name that it has for each. That counts only in a path from there.
    pub outside: BTreeMap<String, BTreeSet<String>>,
    /// Its macros. A call of one says so with `!`.
    pub macros: BTreeSet<String>,
    /// Names that are only lost to other crates, since we can't see how those use them.
    pub for_others: BTreeSet<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Imports {
    pub names: BTreeSet<String>,
    /// The items that it had, or that it passes on. Code elsewhere needs a `use` or a path to get at one.
    pub items: BTreeSet<String>,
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

pub fn is(items: &[Token], at: usize, text: &str) -> bool {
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
        // `extern "C" { .. }`, and not a function that says `extern "C"`.
        let is_foreign = |at: usize| items[at].is("extern") && is(items, at + if items.get(at + 1).is_some_and(|t| t.kind == Kind::Text) { 2 } else { 1 }, "{");
        while at < stop && (items[at].is_in(&BEFORE) || items[at].kind == Kind::Text || items[at].is("(")) {
            let following = if at + 1 < stop { items[at + 1].text.as_str() } else { "" };
            if items[at].is("(") {
                at = closing(items, at);
            } else if is_foreign(at)
                || items[at].is("extern") && following == "crate"
                || items[at].is("const") && !["fn", "unsafe", "async", "extern"].contains(&following)
            {
                break;
            }
            at += 1;
        }
        item.at = at;
        if at >= stop {
            item.end = stop.saturating_sub(1);
            return item;
        }
        let mut bang = at + 1;
        while is(items, bang, "::") {
            bang += 2;
        }
        let bang = Some(bang).filter(|&bang| bang + 1 < stop && is(items, bang, "!"));
        let is_call = bang.is_some();
        item.kind = ITEMS.into_iter().find(|k| items[at].is(k)).unwrap_or(if is_call { "call" } else { "other" });
        item.name = Some(if item.kind == "macro_rules" { at + 2 } else { at + 1 }).filter(|&n| n < stop && (item.kind == "macro_rules" || items[n].is_word()));
        let mut end = at;
        if ["use", "static", "const", "type", "extern"].contains(&item.kind) && !is_foreign(at) {
            while end < stop && !items[end].is(";") {
                end = if items[end].is_in(&["(", "[", "{"]) { closing(items, end) } else { end } + 1;
            }
        } else {
            end = body_or_end(items, at).filter(|&end| end < stop).unwrap_or(stop - 1);
            // `call!(a, S { b });` ends with its `;`.
            if let Some(open) = bang.map(|bang| bang + 1).filter(|&open| item.kind == "call" && open < stop) {
                end = if items[open].is("{") { open } else { closing(items, open) + 1 }.min(stop - 1);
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

pub fn word(token: &Token) -> &str {
    token.text.strip_prefix("r#").unwrap_or(&token.text)
}

pub fn is_upper(text: &str) -> bool {
    text.starts_with(char::is_uppercase)
}

impl Lost {
    fn size(&self) -> usize {
        let imports: usize = self.imports.values().map(|each| each.names.len() + each.items.len() + each.methods.len()).sum();
        self.names.len() + self.macros.len() + self.methods.len() + self.own_methods.len() + self.traits.len() + self.for_others.len() + imports
    }

    /// What another crate that uses this one has to know.
    pub fn passed_on(&self) -> Lost {
        let items = self.imports.values().flat_map(|each| &each.items);
        let names = self.names.iter().chain(&self.macros).chain(&self.for_others).chain(items).cloned().collect();
        Lost { names, methods: self.methods.clone(), traits: self.traits.clone(), own_methods: self.own_methods.clone(), ..Lost::default() }
    }

    /// A trait that another crate lost takes its methods along in each file that names it, or that brings in names without saying which.
    fn follow_traits(&mut self, read: &[(&str, Vec<Token>)]) {
        let mut traits = std::mem::take(&mut self.traits);
        let uses = |items: &[Token]| -> Vec<usize> { (0..items.len()).filter(|&i| items[i].is("use")).collect() };
        loop {
            let size = traits.len();
            for (_, items) in read {
                for at in uses(items) {
                    let end = (at..items.len()).find(|&i| items[i].is(";")).unwrap_or(items.len());
                    for part in parts(items, at + 1, end).iter().filter(|part| part.path.iter().any(|t| t.is("as"))) {
                        let source = part.path.iter().rev().skip(2).find_map(|t| traits.get(word(t)).cloned());
                        traits.entry(part.name.to_string()).or_default().extend(source.into_iter().flatten());
                    }
                }
            }
            traits.retain(|_, methods| !methods.is_empty());
            if traits.len() == size {
                break;
            }
        }
        for (file, items) in read {
            let brings_any = uses(items).iter().any(|&at| items[at..].iter().take_while(|t| !t.is(";")).any(|t| t.is("*")));
            let named = traits.iter().filter(|(name, _)| brings_any || items.iter().any(|t| t.is_word() && word(t) == name.as_str()));
            let methods: Vec<String> = named.flat_map(|(_, methods)| methods.iter().cloned()).collect();
            self.imports.entry(file.to_string()).or_default().methods.extend(methods);
        }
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

pub const STD: [&str; 3] = ["std", "core", "alloc"];

/// The traits of `std`, besides those whose names end in `Ext`.
#[rustfmt::skip]
const STD_TRAITS: &[&str] = &[
    "Add", "AddAssign", "Allocator", "Any", "AsFd", "AsHandle", "AsMut", "AsRawFd", "AsRawHandle", "AsRawSocket", "AsRef", "AsSocket", "Ascii", "AsyncFn", "AsyncFnMut",
    "AsyncFnOnce", "AsyncIterator", "Binary", "BitAnd", "BitAndAssign", "BitOr", "BitOrAssign", "BitXor", "BitXorAssign", "Borrow", "BorrowMut", "BufRead",
    "BuildHasher", "Clone", "CoerceUnsized", "Concat", "Copy", "Coroutine", "Debug", "Default", "Deref", "DerefMut", "DispatchFromDyn", "Display", "Div",
    "DivAssign", "DoubleEndedIterator", "Drop", "Eq", "Error", "ExactSizeIterator", "Extend", "Fn", "FnMut", "FnOnce", "From", "FromIterator", "FromRawFd",
    "FromRawHandle", "FromRawSocket", "FromResidual", "FromStr", "FusedIterator", "Future", "GlobalAlloc", "Hash", "Hasher", "Index", "IndexMut", "Into",
    "IntoFuture", "IntoIterator", "IntoRawFd", "IntoRawHandle", "IntoRawSocket", "IsTerminal", "Iterator", "Join", "LowerExp", "LowerHex", "Mul", "MulAssign",
    "Neg", "Not", "Octal", "Ord", "PartialEq", "PartialOrd", "Pattern", "Pointer", "Product", "RangeBounds", "Read", "Receiver", "Rem", "RemAssign",
    "Searcher", "Seek", "Send", "Shl", "ShlAssign", "Shr", "ShrAssign", "Sized", "SliceIndex", "Step", "Sub", "SubAssign", "Sum", "Sync", "Termination",
    "ToOwned", "ToSocketAddrs", "ToString", "TrustedLen", "Try", "TryFrom", "TryInto", "Tuple", "Unpin", "UnwindSafe", "RefUnwindSafe",
];
/// The methods that `pin_project!` of the crate pin-project-lite writes.
const PROJECTS: [&str; 3] = ["project", "project_ref", "project_replace"];

/// Whether an item calls this macro, by its name or a path to it.
fn is_call_of(items: &[Token], item: &Item, name: &str) -> bool {
    (item.at..item.end).find(|&i| items[i].is("!")).is_some_and(|i| i > item.at && items[i - 1].is(name))
}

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
    wrappers: BTreeSet<String>,
    /// The files with `use other::*`.
    brings_any: BTreeSet<String>,
    /// The macros of this crate.
    macros: BTreeSet<String>,
    /// The names that a path can have for the module of each file, or for one inside it.
    names_of: BTreeMap<String, BTreeSet<String>>,
    /// The types of this crate.
    types: BTreeSet<String>,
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

/// Each macro that is written or called here, with the places of its body or of what it is given.
fn macros(items: &[Token]) -> Vec<(&str, std::ops::Range<usize>, bool)> {
    let bangs = (1..items.len().saturating_sub(1)).filter(|&i| items[i].is("!") && items[i - 1].is_word());
    let all = bangs.filter_map(|i| {
        let is_body = items[i - 1].is("macro_rules");
        let open = if is_body { i + 2 } else { i + 1 };
        let is_open = items.get(open).is_some_and(|t| t.is_in(&["(", "[", "{"]));
        is_open.then(|| (word(&items[if is_body { i + 1 } else { i - 1 }]), open..closing(items, open).min(items.len()), is_body))
    });
    all.collect()
}

/// Where the macros of a crate are called.
struct Callers {
    /// For each macro, the files where what it writes can end up.
    files: BTreeMap<String, BTreeSet<String>>,
    /// Those that could put what they get where names mean something else.
    moving: BTreeSet<String>,
    all: BTreeSet<String>,
}

impl Callers {
    fn new(read: &[(&str, Vec<Token>)]) -> Callers {
        let mut found = Callers { files: BTreeMap::new(), moving: BTreeSet::new(), all: read.iter().map(|(name, _)| name.to_string()).collect() };
        // One that another calls ends up where that one does.
        let mut within: Vec<(String, String)> = vec![];
        for (file, items) in read {
            let all = macros(items);
            for (name, range, is_body) in &all {
                if *is_body {
                    let body = &items[range.clone()];
                    if body.iter().any(|t| t.is_in(&["use", "mod"])) || body.windows(2).any(|w| w[0].is("::") && w[1].is("$")) {
                        found.moving.insert(name.to_string());
                    }
                    continue;
                }
                found.files.entry(name.to_string()).or_default().insert(file.to_string());
                let around = all.iter().filter(|(_, body, is_body)| *is_body && body.contains(&range.start));
                within.extend(around.map(|(outer, _, _)| (outer.to_string(), name.to_string())));
            }
        }
        loop {
            let size: usize = found.files.values().map(BTreeSet::len).sum::<usize>() + found.moving.len();
            for (outer, inner) in &within {
                let more = found.files.get(outer).cloned().unwrap_or_default();
                found.files.entry(inner.clone()).or_default().extend(more);
                if found.moving.contains(inner) {
                    found.moving.insert(outer.clone());
                }
            }
            if size == found.files.values().map(BTreeSet::len).sum::<usize>() + found.moving.len() {
                return found;
            }
        }
    }
}

impl Paths {
    fn new(read: &[(&str, Vec<Token>)]) -> Paths {
        let mut found = Paths { wrappers: wrappers(read), ..Paths::default() };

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
            found.types.extend([after(items, "struct"), after(items, "enum"), after(items, "union")].concat());
            found.modules.extend(after(items, "mod"));
            found.aliases.extend([after(items, "type"), after(items, "as")].concat());
        }
        for (name, items) in read {
            let (folder, own) = name.rsplit_once('/').unwrap_or(("", name));
            let own = own.trim_end_matches(".rs");
            let own = if own == "mod" { folder.rsplit('/').next().unwrap_or(folder) } else { own };
            let inside = items.windows(3).filter(|w| w[0].is("mod") && w[2].is("{")).map(|w| word(&w[1]).to_string());
            found.names_of.entry(name.to_string()).or_default().extend(inside.chain([own.to_string()]));
            found.macros.extend(items.windows(3).filter(|w| w[0].is("macro_rules") && w[1].is("!")).map(|w| word(&w[2]).to_string()));
            // `#[path = "other.rs"] mod name;`
            for w in items.windows(7).filter(|w| w[0].is("path") && w[1].is("=") && w[3].is("]")) {
                let file = w[2].text.trim_matches('"').rsplit('/').next().unwrap_or_default().to_string();
                let Some(called) = w[4..].windows(2).find(|w| w[0].is("mod")).map(|w| word(&w[1]).to_string()) else { continue };
                for (other, _) in read.iter().filter(|(other, _)| other.rsplit('/').next() == Some(&file)) {
                    found.names_of.entry(other.to_string()).or_default().insert(called.clone());
                }
            }
        }
        for (name, items) in read {
            for at in (0..items.len()).filter(|&i| items[i].is("use")) {
                let end = (at..items.len()).find(|&i| items[i].is(";")).unwrap_or(items.len());
                let own = |part: &Part| part.path.iter().find(|t| t.is_word()).is_some_and(|t| found.is_own(word(t)));
                let (ours, others): (Vec<_>, Vec<_>) = parts(items, at + 1, end).into_iter().filter(|part| part.name == "*").partition(own);
                if !ours.is_empty() {
                    found.take_all.insert(name.to_string());
                }
                if !others.is_empty() {
                    found.brings_any.insert(name.to_string());
                }
            }
        }
        found
    }

    fn is_own(&self, head: &str) -> bool {
        ["crate", "self", "super"].contains(&head) || self.modules.contains(head)
    }

    /// Whether a path in `here` that goes through this word can lead to something in that file.
    fn leads(&self, from: &str, here: &str, file: &str) -> bool {
        match from {
            "super" => true,
            "self" => here == file,
            "crate" => !file.contains('/'),
            _ => self.aliases.contains(from) || self.names_of.get(file).is_some_and(|names| names.contains(from)),
        }
    }

    /// The words of a macro's body, with the files that call it, which decide what they mean. What a macro gets means what it does
    /// where the call is, unless the macro has a `use` or a module to put it in. Then it could be of any file.
    fn wide(&self, name: &str, items: &[Token], callers: &Callers) -> BTreeMap<usize, BTreeSet<String>> {
        let mut found = BTreeMap::new();
        for (of, range, is_body) in macros(items) {
            let files = if is_body { callers.files.get(of).into_iter().flatten().cloned().chain([name.to_string()]).collect() } else { callers.all.clone() };
            if is_body || callers.moving.contains(of) {
                for at in range {
                    found.entry(at).or_insert_with(BTreeSet::new).extend(files.iter().cloned());
                }
            }
        }
        found
    }
}

/// Attributes whose words name nothing that code can lose.
const QUIET: [&str; 15] = [
    "allow",
    "cfg",
    "clippy",
    "cold",
    "deny",
    "deprecated",
    "doc",
    "expect",
    "inline",
    "must_use",
    "non_exhaustive",
    "repr",
    "rustfmt",
    "target_feature",
    "warn",
];

/// The tokens that are in such an attribute, or in the condition of a `cfg_attr` or a `cfg!`.
fn quiet(items: &[Token]) -> BTreeSet<usize> {
    let mut found = BTreeSet::new();
    for i in 0..items.len() {
        let open = i + 1 + usize::from(is(items, i + 1, "!"));
        if items[i].is("#") && is(items, open, "[") && open + 1 < items.len() {
            let end = closing(items, open).min(items.len());
            if items[open + 1].is("cfg_attr") {
                found.extend(
                    open..(open + 3..end).find(|&at| items[at].is(",") && closing(items, open + 2) > at && depth(items, open + 3, at) == 0).unwrap_or(end),
                );
            } else if items[open + 1].is_in(&QUIET) && !items[open..end].iter().any(|t| t.is("!")) {
                found.extend(open..end);
            }
        } else if items[i].is("cfg") && is(items, i + 1, "!") && is(items, i + 2, "(") {
            found.extend(i..closing(items, i + 2).min(items.len()));
        }
    }
    found
}

/// How many brackets are open between two places.
fn depth(items: &[Token], start: usize, end: usize) -> usize {
    let count = |marks: &[&str]| items[start..end].iter().filter(|t| t.kind == Kind::Mark && t.is_in(marks)).count();
    count(&["(", "[", "{"]).saturating_sub(count(&[")", "]", "}"]))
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
pub struct Part<'a> {
    start: usize,
    end: usize,
    pub name: &'a str,
    pub path: Vec<&'a Token>,
}

pub fn parts(items: &[Token], start: usize, end: usize) -> Vec<Part<'_>> {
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
    /// All that `use other::*` could bring, if we can tell.
    brought: Option<BTreeSet<String>>,
    items: BTreeSet<String>,
    methods: BTreeMap<String, BTreeSet<String>>,
    /// The words that macros get, which can name an item, and whether some macro writes a trait with such a name.
    given: BTreeSet<String>,
    makes_traits: bool,
    /// Its macros, which `#[macro_use]` brings in without a path.
    macros: BTreeSet<String>,
}

impl Names {
    /// Whether the last word of a path is no trait as far as the sources show. A trait's methods would have to go too.
    fn is_no_trait(&self, words: &[&str], name: &str) -> bool {
        let is_constant = name.len() > 1 && !name.chars().any(char::is_lowercase);
        let is_variant = words.iter().position(|w| *w == name).is_some_and(|at| at > 0 && is_upper(words[at - 1]));
        self.items.contains(name) || is_constant || is_variant || !self.makes_traits && self.given.contains(name)
    }
}

fn names(sources: &[Source]) -> Names {
    let mut found = Names { brought: brought(sources), ..Names::default() };
    for (_, text) in sources {
        let items = tokens(text);
        found.makes_traits |= items.windows(2).any(|w| w[0].is("trait") && w[1].is("$"));
        for (_, range, is_body) in macros(&items) {
            if !is_body {
                found.given.extend(items[range].iter().filter(|t| t.is_word()).map(|t| word(t).to_string()));
            }
        }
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
                    let is_trait = |name: &str| STD_TRAITS.contains(&name) || name.ends_with("Ext") || name == "*" || name == "self";
                    matches!(words[..], ["std" | "core" | "alloc", .., name] if !is_trait(name) && !YET_TRAITS.contains(&name))
                };
                if parts.iter().any(|part| part.name == "Future" && part.path.first().is_some_and(|t| STD.contains(&word(t)))) {
                    found.methods.entry("Future".to_string()).or_default().insert("poll".to_string());
                }
                found.items.extend(parts.iter().filter(is_plain).map(|part| part.name.to_string()));
            } else if items[i].is_in(&["macro_rules", "proc_macro_derive"]) && i + 2 < items.len() {
                found.items.insert(items[i + 2].text.clone());
                found.macros.insert(items[i + 2].text.clone());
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
    let mut unclear = BTreeSet::new();
    for (_, items) in read {
        for i in (0..items.len().saturating_sub(1)).filter(|&i| items[i].is("trait") && items[i + 1].is_word()) {
            let name = word(&items[i + 1]).to_string();
            // If there are two, both go.
            found.entry(name).or_insert_with(BTreeSet::new).extend(members(items, &Item::new(items, i, items.len())));
        }
    }
    // A `use` could give the same word to another trait.
    let is_module = |name: &Token| read.iter().any(|(_, items)| items.windows(2).any(|pair| pair[0].is("mod") && pair[1].is(&name.text)));
    for (_, items) in read {
        for at in (0..items.len()).filter(|&i| items[i].is("use")) {
            let end = (at..items.len()).find(|&i| items[i].is(";")).unwrap_or(items.len());
            for part in parts(items, at + 1, end) {
                let is_ours = part.path.iter().find(|t| t.is_word()).is_some_and(|t| t.is_in(&["crate", "self", "super"]) || is_module(t));
                if !is_ours || part.path.iter().any(|t| t.is("as")) {
                    unclear.insert(part.name.to_string());
                }
            }
        }
    }
    found.retain(|name, _| !unclear.contains(name));
    found
}

/// The name of each missing crate, with the texts of it and all that it uses.
/// A file of a crate that we don't have, after the name of its library. Files of the crates that it uses follow its own.
pub type Source = (String, Text);
pub type Missing = [(String, Vec<Source>)];

/// What to leave out of `files`. `refused` has the file and offset of each place outside a body that Rattle can't read, and `before` is what the crates that we do have lost themselves.
pub fn without(files: &[(&str, &[char])], missing: &Missing, refused: &[(String, usize)], before: Lost) -> Result<Found, Stop> {
    without_from(files, missing, refused, before, &|_| vec![])
}

/// The same, with a way to read the sources of a crate that we do have, by the name that this one has for it. A macro of it can write items here.
pub fn without_from(
    files: &[(&str, &[char])],
    missing: &Missing,
    refused: &[(String, usize)],
    before: Lost,
    others: &dyn Fn(&str) -> Vec<Source>,
) -> Result<Found, Stop> {
    let rules = Rules { others, read: RefCell::default() };
    let known = missing.iter().map(|(name, sources)| (name.clone(), names(sources))).collect();
    let mut lost = before;
    lost.imports.clear();
    lost.names.extend(missing.iter().map(|(name, _)| name.clone()));
    let read: Vec<(&str, Vec<Token>)> = files.iter().map(|(name, text)| (*name, tokens(text))).collect();
    lost.follow(&read);
    lost.follow_traits(&read);
    let own = own_traits(&read);
    let paths = Paths::new(&read);
    let callers = Callers::new(&read);
    let quiets: Vec<_> = read.iter().map(|(name, items)| (quiet(items), paths.wide(name, items, &callers))).collect();
    // An impl of a trait that goes does no harm to its type. So an impl takes its type along only once all else is settled.
    let mut settled = false;
    loop {
        let size = lost.size();
        let mut cuts = Cuts::new();
        let mut asides = BTreeSet::new();
        let mut words = BTreeMap::new();
        for ((name, items), (quiet, wide)) in read.iter().zip(&quiets) {
            let mut walk = Walk {
                read: &read,
                rules: &rules,
                quiet,
                wide,
                file: name,
                items,
                missing,
                known: &known,
                refused,
                own: &own,
                paths: &paths,
                of: None,
                settled,
                within: 0,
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

/// The files with macros of other crates, each read once.
struct Rules<'a> {
    others: &'a dyn Fn(&str) -> Vec<Source>,
    read: RefCell<BTreeMap<String, Rc<Vec<Vec<Token>>>>>,
}

impl Rules<'_> {
    fn of(&self, library: &str, missing: &Missing) -> Rc<Vec<Vec<Token>>> {
        if let Some(found) = self.read.borrow().get(library) {
            return found.clone();
        }
        let sources = get(missing, library).cloned().unwrap_or_else(|| (self.others)(library));
        let first = sources.first().map(|(of, _)| of.clone()).unwrap_or_default();
        let files =
            sources.iter().filter(|(of, _)| *of == first).map(|(_, text)| tokens(text)).filter(|items| items.iter().any(|t| t.is("macro_rules"))).collect();
        self.read.borrow_mut().entry(library.to_string()).or_insert(Rc::new(files)).clone()
    }
}

struct Walk<'a> {
    rules: &'a Rules<'a>,
    file: &'a str,
    items: &'a [Token],
    read: &'a [(&'a str, Vec<Token>)],
    /// The words that name nothing.
    quiet: &'a BTreeSet<usize>,
    /// The words that mean what they do in these files.
    wide: &'a BTreeMap<usize, BTreeSet<String>>,
    missing: &'a Missing,
    known: &'a Vec<(String, Names)>,
    refused: &'a [(String, usize)],
    own: &'a BTreeMap<String, BTreeSet<String>>,
    paths: &'a Paths,
    /// The type of the impl that we are in, if it is of no trait and has a plain name.
    of: Option<String>,
    settled: bool,
    /// How many calls of macros we are in, all of which go with what they write.
    within: usize,
    lost: Lost,
    cuts: Vec<(usize, usize)>,
    asides: Vec<usize>,
    words: RefCell<BTreeMap<usize, String>>,
}

impl<'a> Walk<'a> {
    fn cut(&mut self, first: usize, last: usize) {
        // With the comments before it, since a macro would take one for an attribute.
        let start = if first > 0 { self.items[first - 1].end } else { 0 };
        self.cuts.push((start, self.items[last].end));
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
            Kind::Text | Kind::Raw => in_format(&items[i].text).find(|name| self.loses_name(name, &[])).map(String::from),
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
        self.imports_of(self.file)
    }

    fn imports_of<'b>(&'b self, here: &'b str) -> impl Iterator<Item = &'b Imports> {
        let all = self.paths.take_all.contains(here);
        self.lost.imports.iter().filter(move |(file, _)| all || *file == here).map(|(_, each)| each)
    }

    fn loses_word(&self, i: usize) -> bool {
        let (items, name) = (self.items, word(&self.items[i]));
        let follows = |sign: &str| i > 0 && items[i - 1].is(sign);
        // `$load` is a macro's own name for what it is given.
        if self.quiet.contains(&i) || follows("$") {
            return false;
        }
        let is_member = follows(".") && !(i > 1 && items[i - 2].is(".")); // and not the end of a range
        let path = before_in_path(items, i);
        let head = path.last().copied().unwrap_or("");
        if follows("::") && path.is_empty() && !(i > 1 && items[i - 2].is(">")) {
            return self.is_missing(name); // `::other`
        }
        if is(items, i + 1, "!") && !is(items, i + 2, "=") && self.lost.macros.contains(name) {
            return true;
        }
        let in_file = |file: &String| self.loses_name_in(file, name, &path);
        if !is_member && self.wide.get(&i).map_or_else(|| self.loses_name(name, &path), |files| files.iter().any(in_file))
            || path.iter().any(|from| self.lost.outside.get(*from).is_some_and(|gone| gone.contains(name)))
        {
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
            || self.lost.traits.values().any(|methods| methods.contains(name))
            || self.imports().any(|each| each.methods.contains(name))
            || self.lost.own_methods.iter().any(|(owner, method)| method == name && (!is_plain || owner == of))
    }

    /// Whether a name is lost, with the words before it in its path, the nearest first.
    fn loses_name(&self, name: &str, path: &[&str]) -> bool {
        self.loses_name_in(self.file, name, path)
    }

    fn loses_name_in(&self, here: &str, name: &str, path: &[&str]) -> bool {
        if path.last().is_some_and(|head| STD.contains(head) && !self.lost.names.contains(*head)) {
            return false;
        }
        if self.lost.names.contains(name) {
            return true;
        }
        let has = |each: &Imports| each.names.contains(name) || each.items.contains(name);
        let Some(from) = path.first() else { return self.imports_of(here).any(has) };
        if is_upper(from) {
            return false; // a type has no items
        }
        let leads = |file: &str| self.paths.leads(from, here, file);
        self.lost.imports.iter().any(|(file, each)| has(each) && leads(file))
            // It can come from anywhere through `use other::*`.
            || self.paths.take_all.iter().any(|file| leads(file)) && self.lost.imports.values().any(has)
    }

    fn loses_path(&self, path: &[&str]) -> bool {
        let before = |at: usize| path[..at].iter().rev().copied().collect::<Vec<_>>();
        path.iter().enumerate().any(|(at, name)| self.loses_name(name, &before(at)))
    }

    /// Lose all that a macro's call can write. False if we can't tell what that is.
    /// Lose what a call of a macro of this crate writes, as if it stood here.
    fn lose_made(&mut self, path: &[&str], name: &str, given: &[Token], call: &Item, in_impl: bool) -> bool {
        let is_rules = |items: &[Token], i: usize| items[i].is("macro_rules") && items.get(i + 2).is_some_and(|t| t.is(name)) && i + 3 < items.len();
        let of = |items: &[Token], home: &str| -> Vec<Option<Vec<Token>>> {
            (0..items.len()).filter(|&i| is_rules(items, i)).map(|i| expanded(&arms(items, i + 3)?, given, home)).collect()
        };
        let is_ours = path.last().is_none_or(|head| self.paths.is_own(head));
        let mut all: Vec<_> = self.read.iter().filter(|_| is_ours).flat_map(|(_, items)| of(items, "crate")).collect();
        if all.is_empty() {
            // `other::call!`, or `use other::call;` first.
            let imported = || {
                let uses = |items: &'a [Token]| {
                    (0..items.len())
                        .filter(|&i| items[i].is("use"))
                        .flat_map(|i| parts(items, i + 1, (i..items.len()).find(|&j| items[j].is(";")).unwrap_or(items.len())))
                        .collect::<Vec<_>>()
                };
                let part = self.read.iter().flat_map(|(_, items)| uses(items)).find(|part| part.name == name && !part.path.iter().any(|t| t.is("as")))?;
                part.path.iter().find(|t| t.is_word()).map(|t| word(t))
            };
            if let Some(library) = path.last().copied().or_else(imported) {
                all = self.rules.of(library, self.missing).iter().flat_map(|items| of(items, library)).collect();
            }
        }
        let made: Option<Vec<Vec<Token>>> = all.into_iter().collect();
        let Some(made) = made.filter(|made| !made.is_empty() && self.within < 20) else { return false };

        let before = self.lost.clone();
        for items in &made {
            let mut walk = Walk {
                items,
                quiet: &quiet(items),
                wide: &BTreeMap::new(),
                of: self.of.clone(),
                within: self.within + 1,
                lost: std::mem::take(&mut self.lost),
                cuts: vec![],
                asides: vec![],
                words: RefCell::default(),
                ..*self
            };
            let is_done = walk.all(split(items, 0, items.len()), in_impl.then_some(if self.of.is_some() { "type" } else { "" })).is_ok();
            self.lost = walk.lost;
            if !is_done {
                self.lost = before;
                return false;
            }
        }
        self.cut(call.first, call.end);
        true
    }
    fn lose_written(&mut self, call: &Item, in_impl: bool) -> bool {
        let items = self.items;
        let Some(bang) = (call.at + 1..call.end).find(|&i| items[i].is("!")).filter(|bang| bang + 1 < call.end) else { return false };
        let given = &items[bang + 2..closing(items, bang + 1).min(call.end)];
        if self.lose_made(&before_in_path(items, bang - 1), word(&items[bang - 1]), given, call, in_impl) {
            return true;
        }
        let name = word(&items[bang - 1]);
        // It can also be a macro of the missing crate, which had nothing of ours to call.
        let from_there = || {
            let sources = get(self.missing, before_in_path(items, bang - 1).last().unwrap_or(&""))?;
            let read: Vec<(&str, Vec<Token>)> = sources.iter().map(|(_, text)| ("", tokens(text))).collect();
            written(&read, name, given, in_impl)
        };
        let Some(found) = written(self.read, name, given, in_impl).or_else(from_there) else { return false };
        // An impl for a type of the language, or of `std`, leaves no name to lose, but a trait of this crate can go.
        let is_own = |name: &String| self.paths.types.contains(name) || found.items.contains(name);
        let (own, others): (Vec<_>, Vec<_>) = found.impls.iter().partition(|(_, of)| is_own(of));
        if !others.iter().all(|(name, _)| self.own.contains_key(name)) {
            return false;
        }
        for (name, _) in others {
            self.lost.traits.insert(name.clone(), self.own[name].clone());
            self.lost.names.insert(name.clone());
        }
        self.lost.names.extend(own.into_iter().map(|(_, of)| of).filter(|of| !found.items.contains(*of)).cloned());
        self.lose_here(found.items);
        self.lost.own_methods.extend(found.own_methods);

        match &self.of {
            Some(of) => self.lost.own_methods.extend(found.methods.into_iter().map(|name| (of.clone(), name))),
            None => self.lost.methods.extend(found.methods),
        }
        self.cut(call.first, call.end);
        true
    }

    /// Whether this file has a type of that name.
    fn is_from_here(&self, name: &str) -> bool {
        self.items.windows(2).any(|pair| pair[0].is_in(&["struct", "enum", "union"]) && pair[1].is(name))
    }

    /// The trait that a path leads to, if it is one of this crate.
    fn own_trait<'b>(&self, path: &[&'b str]) -> Option<&'b str> {
        // `use other::*` doesn't hide a trait that the file has or brings in by its name.
        let is_sure = |name: &str| {
            let of_file = || self.read.iter().filter(|(file, _)| *file == self.file).flat_map(|(_, items)| items.windows(2));
            let is_named = || of_file().any(|w| w[0].is("trait") && w[1].is(name) || w[0].is_in(&["::", "{", ","]) && w[1].is(name));
            !self.paths.brings_any.contains(self.file) || is_named()
        };
        path.last().copied().filter(|name| if path.len() == 1 { is_sure(name) } else { self.paths.is_own(path[0]) })
    }

    /// Lose items of this file.
    fn lose_here(&mut self, names: impl IntoIterator<Item = String>) {
        self.lost.imports.entry(self.file.to_string()).or_default().items.extend(names);
    }

    /// Lose what a `use` brings. Unless it says `pub`, only its own file has that.
    fn lose_import(&mut self, item: &Item, names: &[String], methods: &BTreeSet<String>) {
        if (item.start..item.at).any(|i| self.items[i].is("pub")) {
            self.lose_here(names.iter().cloned());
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
        if self.within > 0 {
            return true;
        }
        let within = self.items[start].start..self.items.get(end).map_or(usize::MAX, |t| t.start);
        self.refused.iter().any(|(file, at)| file == self.file && within.contains(at))
    }

    /// Lose an item's own name, and cut it.
    fn lose(&mut self, item: &Item, owner: Option<&str>) -> Result<(), Stop> {
        let Some(name) = item.name else { return self.stop(item, "Rox can't tell the name of an item here") };
        let name = word(&self.items[name]).to_string();
        if item.kind == "trait" {
            // A call that stayed could find another method of the same name.
            let methods = members(self.items, item);
            self.lost.traits.entry(name.clone()).or_default().extend(methods);
        }
        match (&self.of, owner) {
            (Some(of), Some("type")) => {
                self.lost.own_methods.insert((of.clone(), name));
            }
            (_, Some(_)) => {
                self.lost.methods.insert(name);
            }
            (_, None) => self.lose_here([name]),
        }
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
                    if self.within > 0 {
                        return self.stop(item, "a macro here brings in another crate");
                    }
                    if items.get(item.at + 2).is_some_and(|t| self.is_missing(word(t))) {
                        self.lost.names.insert(word(&items[item.end - 1]).to_string());
                        if (item.first..item.at).any(|i| items[i].is("macro_use")) {
                            let known = get(self.known, word(&items[item.at + 2]));
                            self.lost.macros.extend(known.into_iter().flat_map(|known| known.macros.iter().cloned()));
                        }
                        self.cut(item.first, item.end);
                    }
                    continue;
                }
                "macro_rules" => {
                    if let Some(name) = item.name.filter(|_| self.within > 0 || self.loses(item.at, item.end + 1)) {
                        self.lost.macros.insert(items[name].text.clone());
                    }
                    continue;
                }
                _ => {}
            }
            // What is in a module or an impl is looked at there, and a body has its own way out.
            let wraps = item.kind == "call" && self.paths.wrappers.contains(word(&items[item.at])) && !self.loses(item.at, item.at + 1);
            let own_end = if wraps || ["mod", "impl", "fn"].contains(&item.kind) { item.block.unwrap_or(item.end) } else { item.end + 1 };
            let gone = self.attributes(item) | self.refuses(item.first, own_end);
            match item.kind {
                "call" if wraps && !gone && item.block.is_some() => {
                    if self.all(split(items, item.block.unwrap_or(item.end) + 1, items.len().min(closing(items, item.block.unwrap_or(item.end)))), owner)? {
                        return Ok(true);
                    }
                }
                "call" | "other" => {
                    if (gone || self.loses(item.start, item.end + 1)) && self.only_for_lost_types(item) {
                        self.cut(item.first, item.end);
                    } else if gone || self.loses(item.start, item.end + 1) {
                        let Some((of, more)) = projected(&items[item.at..item.end + 1]).filter(|_| is_call_of(items, item, "pin_project")) else {
                            if owner == Some("trait") {
                                return Ok(true);
                            }
                            if !self.lose_written(item, owner.is_some()) {
                                return self.stop(item, "a macro here writes items with it");
                            }
                            continue;
                        };
                        // It writes the type, others with the names that it gives them, and these methods.
                        self.lost.own_methods.extend(PROJECTS.map(|method| (of.clone(), method.to_string())));
                        self.lose_here(more.into_iter().chain([of]));
                        self.cut(item.first, item.end);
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
                    let header = item.at..item.block.unwrap_or(item.end);
                    // `loop {}` can't be `impl Iterator`, so such a function goes with its body.
                    let hides_type = header.clone().find(|&i| items[i].is("->")).is_some_and(|i| items[i..header.end].iter().any(|t| t.is("impl")));
                    if gone || self.loses(header.start, header.end) || hides_type && self.loses(header.end, item.end) {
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
                        let named = (item.start..item.end)
                            .filter(|&i| items[i].is_in(&["fn", "static", "type"]))
                            .map(|i| if is(items, i + 1, "mut") { i + 2 } else { i + 1 });
                        self.lose_here(named.map(|i| word(&items[i]).to_string()).collect::<Vec<_>>());
                        self.cut(item.first, item.end);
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
        let is_whole = !gone && !self.loses(item.at, block);
        // What a macro writes goes method by method, and the type can stay.
        if is_whole || self.within > 0 && split_at.is_none() && !self.loses(item.at, block) {
            let kept = self.cuts.len();
            // The last word of its path, as in `module::Type<T>`.
            let end = (of..bounds).find(|&i| items[i].is("<")).unwrap_or(bounds);
            let plain = (of..end).all(|i| items[i].is_word() || items[i].is("::")) && end > of && !generic.contains(&items[end - 1].text.as_str());
            self.of = (split_at.is_none() && plain).then(|| word(&items[end - 1]).to_string());
            if self.within > 0 && self.of.is_none() && split_at.is_none() {
                return self.stop(item, "Rox can't tell the type of an impl here");
            }
            gone = self.all(split(items, block + 1, item.end), Some(if split_at.is_some() { "trait" } else { "type" }))?;
            self.of = None;

            if !gone {
                return Ok(());
            }
            self.cuts.truncate(kept);
        }
        self.cut(item.first, item.end);
        // The check of `pin_project!` that nobody implements `Drop` for its type. It is done when code is built, and does nothing when it runs.
        let is_check = |name: &str| items[item.at..block].iter().any(|t| t.is(name));
        if ["Index", "DetectDrop", "Drop"].into_iter().all(is_check) {
            return Ok(());
        }
        let mut trait_path = None;
        if let Some(split_at) = split_at {
            let (mut depth, mut path) = (0, vec![]);
            for (i, token) in items.iter().enumerate().take(split_at).skip(parameters + 1) {
                depth += turn(i);
                if token.is_word() && depth == 0 {
                    path.push(word(token));
                }
            }
            if self.loses_path(&path)
                || (!self.refuses(item.first, item.end + 1) || self.within > 0 && self.loses(item.at, block))
                    && path.last().is_some_and(|last| BY_ARGUMENT.contains(last))
            {
                return Ok(());
            }
            let is_std = |(name, _): &&(&str, &[&str])| path.last() == Some(name) && !self.own.contains_key(*name);
            let stays = |name: &str| (parameters + 1..split_at).any(|i| items[i].is(name) && is(items, i + 1, "<") && self.stays_itself(i + 2));
            let operates = OPERATORS.iter().find(is_std).filter(|(name, _)| stays(name));
            if let Some((_, methods)) = operates.or(BY_METHOD.iter().find(is_std))
                && !items[item.at..block].iter().any(|t| t.is_in(&FALLBACK))
            {
                // `Type::default()` names the type, unless it is something like `<&Type>::default()`.
                let end = (of..bounds).find(|&i| items[i].is("<")).unwrap_or(bounds);
                let named = Some(word(&items[end - 1]))
                    .filter(|name| end > of && is_upper(name) && !generic.contains(name) && items[of..end].iter().all(|t| t.is_word() || t.is("::")));
                match named {
                    Some(name) if methods.iter().all(|method| STATIC.contains(method)) => {
                        self.lost.own_methods.extend(methods.iter().map(|method| (name.to_string(), method.to_string())))
                    }
                    _ => self.lost.methods.extend(methods.iter().map(|method| method.to_string())),
                }
                return Ok(());
            }
            // A trait without methods can't change what a call means. All that needs this impl has no meaning without it.
            if let Some(name) = self.own_trait(&path)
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
            let own = trait_path.as_deref().and_then(|path| self.own.get_key_value(self.own_trait(path)?));
            let types = items[of..bounds.max(of)].iter().filter(|t| t.is_word() && is_upper(&t.text) && !t.is_in(&generic));
            // Its first name is the one that it is of. Another in it would take along more than it has to.
            let (here, elsewhere): (Vec<String>, Vec<String>) = types.take(1).map(|t| word(t).to_string()).partition(|name| self.is_from_here(name));
            // Rather a trait of this crate than a type of `std`.
            let is_better = own.is_some() && !here.iter().chain(&elsewhere).any(|name| self.paths.types.contains(name));
            if !is_better {
                self.lose_here(here);
                self.lost.names.extend(elsewhere);
            }
            if is_better || !self.loses(of, bounds) {
                // A trait of this crate can go instead, with all that names it or a method of it.
                let Some((name, methods)) = own else { return self.stop(item, "an impl for a built-in type needs it") };
                self.lost.names.insert(name.clone());
                self.lost.traits.insert(name.clone(), methods.clone());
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
                other => {
                    let is_macro = !KNOWN.contains(&other) && !is_help(at);
                    gone |= is_macro;
                    if is_macro {
                        // It can write types by names that it is given, such as `#[data(marker(Name))]`.
                        let named = items[at + 3..end].iter().filter(|t| t.is_word() && is_upper(&t.text)).map(|t| word(t).to_string());
                        self.lose_here(named.collect::<Vec<_>>());
                    }
                }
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
                    let Some(names) = known.brought.as_ref().filter(|_| !sources.is_empty()) else {
                        return self.stop(item, format!("`use {}::*` could bring in any name", words[0]));
                    };
                    let methods = known.methods.values().flatten().cloned().collect();
                    self.lose_import(item, &names.iter().cloned().collect::<Vec<_>>(), &methods);
                    going.push((part.start, part.end));
                    continue;
                }
                let renamed = words.len() > 2 && words[words.len() - 2] == "as";
                let source = words[words.len() - if renamed { 3 } else { 1 }];
                if let Some(methods) = known.methods.get(source) {
                    self.lose_import(item, &[], methods);
                } else if is_upper(source) && !known.is_no_trait(&words, source) && !sources.is_empty() {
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
            } else if self.within > 0 {
                if part.name == "*" {
                    return self.stop(item, "a macro here brings in any name");
                }
            } else if words.is_empty() || !self.loses_path(&words) && !words.iter().any(|name| self.lost.macros.contains(*name)) {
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
