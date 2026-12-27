//! Leave out of a crate what Rattle can't read, and all that needs it, so that the rest can still be checked.
//! That is another crate, or an item of this one.
//!
//! What is left has to mean what it meant before. So we follow names. A name is lost if it comes from the missing
//! crate, if Rattle refuses its item, or if its item needs a lost name. An item that needs one is cut, and a function whose body alone needs one
//! keeps its header and is set aside. We compare words and not meanings, so we lose too much rather than too little.
//! Where a name could be lost without a word that shows it, such as in `use other::*`, we stop.

use crate::bridge;
use crate::expand::{arms, expanded, sure};
use crate::needing::{DYN, Given, Gone, NO_SIZE, Needed, needing};
use crate::roxify::only_impls;
use crate::source::{Kind, Text, Token, body_or_end, closing, get, is_import, tokens};
use crate::written::{brought, projected, wrappers, written};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;
use std::sync::Arc;

const ITEMS: [&str; 13] = ["fn", "mod", "struct", "enum", "union", "use", "impl", "static", "const", "trait", "type", "macro_rules", "extern"];
/// What can stand between `pub` and the name of an item.
const DEFINE: [&str; 14] = ["const", "static", "mut", "fn", "struct", "enum", "union", "type", "trait", "mod", "unsafe", "extern", "async", "safe"];
const BEFORE: [&str; 8] = ["pub", "unsafe", "async", "default", "extern", "const", "crate", "safe"];
#[rustfmt::skip]
const KNOWN: [&str; 37] = [
    "allow", "automatically_derived", "cfg", "cfg_attr", "cold", "default", "deny", "deprecated", "derive", "doc", "expect", "export_name", "forbid",
    "global_allocator", "ignore", "inline", "link", "link_name", "link_section", "macro_export", "macro_use", "must_use", "no_mangle", "non_exhaustive",
    "panic_handler", "path", "repr", "rustfmt", "clippy", "diagnostic", "miri", "should_panic", "target_feature", "test", "track_caller", "unsafe", "warn",
];
/// Derives known to write only an impl of their own trait. Another could write methods that nothing here names.
const ONLY_THEIR_TRAIT: [&str; 2] = ["Serialize", "Deserialize"];
/// Attributes that rewrite only the body of a function, and the crate that each comes from.
const ONLY_THE_BODY: [(&str, &str); 1] = [("instrument", "tracing")];
/// Another type's value has to be there for one of these to matter, and then a lost name shows it.
const BY_ARGUMENT: [&str; 2] = ["From", "TryFrom"];
/// Rattle has a `Box<Path>`, and none of these.
const UNBOXED: [&str; 2] = ["CStr", "OsStr"];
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
#[rustfmt::skip]
const BY_METHOD: [(&str, &[&str]); 6] = [
    ("IntoIterator", &["into_iter"]), ("FromIterator", &["from_iter"]), ("Extend", &["extend"]), ("Default", &["default"]),
    ("AsRef", &["as_ref"]), ("AsMut", &["as_mut"]),
];
/// All the words that a type of the ranges of `std` can have. A bare number, or a reference, never turns into one.
const RANGES: [&str; 13] =
    ["Range", "RangeFrom", "RangeFull", "RangeInclusive", "RangeTo", "RangeToInclusive", "Bound", "usize", "ops", "core", "std", "::", ","];
/// Those of them that take no `self`.
const STATIC: [&str; 2] = ["from_iter", "default"];
/// What a bare number is if nothing else decides. Without an impl for these, it could become what another impl is for.
pub const FALLBACK: [&str; 6] = ["i32", "f64", "c_int", "c_double", "RawFd", "pid_t"];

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
    /// The same for those that aren't public, and the methods of traits that aren't. No other crate can call them, and in one, `rustc` passes them over.
    pub inside: Inside,
    /// What each file loses only for itself, since it imports it and doesn't pass it on.
    pub imports: BTreeMap<String, Imports>,
    /// What the crates that this one uses have lost, by the name that it has for each. That counts only in a path from there.
    pub outside: BTreeMap<String, BTreeSet<String>>,
    /// The traits that some type lost, where only the methods of the trait went with that. See `needing`.
    pub gone: Gone,
    /// The methods that go with those here. Another crate finds its own, since it can have values of other types.
    pub needed: Needed,
    /// What the files of this crate and of those that it uses give their types.
    pub given: Arc<Given>,
    /// Its macros. A call of one says so with `!`.
    pub macros: BTreeSet<String>,
    /// Names that are only lost to other crates, since we can't see how those use them.
    pub for_others: BTreeSet<String>,
    /// The modules that go, with the file that declares each.
    pub modules: BTreeSet<(String, String)>,
    /// The places where Rattle asks to delete a method, since its trait has one ready-made. Each can go by itself.
    pub overrides: BTreeSet<(String, usize)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Inside {
    pub methods: BTreeSet<String>,
    pub own_methods: BTreeSet<(String, String)>,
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
        while at < stop && !is(items, at + 1, "!") && (items[at].is_in(&BEFORE) || items[at].kind == Kind::Text || items[at].is("(")) {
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
        self.names.len()
            + self.macros.len()
            + self.methods.len()
            + self.own_methods.len()
            + self.inside.methods.len()
            + self.inside.own_methods.len()
            + self.traits.len()
            + self.for_others.len()
            + self.gone.len()
            + self.needed.len()
            + self.modules.len()
            + imports
    }

    /// What another crate that uses this one has to know.
    pub fn passed_on(&self) -> Lost {
        let items = self.imports.values().flat_map(|each| &each.items);
        let names = self.names.iter().chain(&self.macros).chain(&self.for_others).chain(items).cloned().collect();
        Lost {
            names,
            methods: self.methods.clone(),
            traits: self.traits.clone(),
            own_methods: self.own_methods.clone(),
            gone: self.gone.clone(),
            ..Lost::default()
        }
    }

    /// A trait that another crate lost takes its methods along in each file that names it, or that brings in names without saying which.
    fn follow_traits(&mut self, read: &[(&str, Vec<Token>)]) {
        let mut traits = std::mem::take(&mut self.traits);
        let uses = |items: &[Token]| -> Vec<usize> { (0..items.len()).filter(|&i| is_import(items, i)).collect() };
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
                    if is_import(items, at) {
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
    "ToOwned", "ToSocketAddrs", "ToString", "TrustedLen", "Try", "TryFrom", "TryInto", "Tuple", "Unpin", "UnwindSafe", "RefUnwindSafe", "Unsize",
    "UpperExp", "UpperHex", "Wake", "LocalWake", "Write", "ZeroablePrimitive", "Freeze", "Destruct", "Random", "SliceConcat",
];
/// Traits elsewhere in `std` that Rattle's doesn't have, with their methods. All that `AsciiExt` was for has methods of its own by those names.
const LACKING: [(&str, &[&str]); 2] = [("GlobalAlloc", &["alloc", "alloc_zeroed", "dealloc", "realloc"]), ("AsciiExt", &[])];
/// The traits in `std::os` for Unix, with all methods of each, from the documentation of Rust 1.100. Rattle's `std` has few of them.
#[rustfmt::skip]
const OS_TRAITS: [(&str, &[&str]); 21] = [
    ("OsStrExt", &["as_bytes", "from_bytes"]),
    ("OsStringExt", &["from_vec", "into_vec"]),
    ("DirBuilderExt", &["mode"]),
    ("DirEntryExt", &["ino"]),
    ("FileExt", &["read_at", "read_buf_at", "read_buf_exact_at", "read_exact_at", "read_vectored_at", "write_all_at", "write_at", "write_vectored_at"]),
    ("FileTypeExt", &["is_block_device", "is_char_device", "is_fifo", "is_socket"]),
    ("MetadataExt", &["atime", "atime_nsec", "blksize", "blocks", "ctime", "ctime_nsec", "dev", "gid", "ino", "mode", "mtime", "mtime_nsec", "nlink", "rdev", "size", "uid", "as_raw_stat", "st_atime", "st_atime_nsec", "st_blksize", "st_blocks", "st_ctime", "st_ctime_nsec", "st_dev", "st_gid", "st_ino", "st_mode", "st_mtime", "st_mtime_nsec", "st_nlink", "st_rdev", "st_size", "st_uid"]),
    ("OpenOptionsExt", &["custom_flags", "mode"]),
    ("PermissionsExt", &["from_mode", "mode", "set_mode"]),
    ("StdioExt", &["replace_fd", "set_fd", "take_fd"]),
    ("ChildExt", &["kill_process_group", "send_process_group_signal", "send_signal", "into_pidfd", "pidfd"]),
    ("CommandExt", &["arg0", "before_exec", "chroot", "exec", "gid", "groups", "pre_exec", "process_group", "setsid", "uid", "create_pidfd"]),
    ("ExitStatusExt", &["continued", "core_dumped", "from_raw", "into_raw", "signal", "stopped_signal"]),
    ("JoinHandleExt", &["as_pthread_t", "into_pthread_t"]),
    ("SocketAddrExt", &["as_abstract_name", "from_abstract_name"]),
    ("TcpStreamExt", &["deferaccept", "quickack", "set_deferaccept", "set_quickack"]),
    ("UnixSocketExt", &["passcred", "set_passcred"]),
    ("AsFd", &["as_fd"]),
    ("AsRawFd", &["as_raw_fd"]),
    ("FromRawFd", &["from_raw_fd"]),
    ("IntoRawFd", &["into_raw_fd"]),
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
    /// The methods that each of them calls, itself or in another macro. The file with the call has to have them in scope.
    called: BTreeMap<String, BTreeSet<String>>,
    /// The names that a path can have for the module of each file, or for one inside it.
    names_of: BTreeMap<String, BTreeSet<String>>,
    /// The modules that each file declares.
    declared: BTreeMap<String, BTreeSet<String>>,
    /// The modules that each file passes on from another, as `pub use sys::name` does.
    passed: BTreeMap<String, BTreeSet<String>>,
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

fn called_in_macros(read: &[(&str, Vec<Token>)]) -> BTreeMap<String, BTreeSet<String>> {
    let (mut found, mut within) = (BTreeMap::<String, BTreeSet<String>>::new(), BTreeMap::<String, BTreeSet<String>>::new());
    for (_, items) in read {
        for i in (0..items.len().saturating_sub(3)).filter(|&i| items[i].is("macro_rules") && items[i + 1].is("!")) {
            let (name, open) = (word(&items[i + 2]).to_string(), i + 3);
            for at in open..closing(items, open).min(items.len() - 1) {
                let next = word(&items[at + 1]).to_string();
                if items[at].is(".") && items[at + 1].is_word() && !is(items, at.wrapping_sub(1), ".") {
                    found.entry(name.clone()).or_default().insert(next);
                } else if items[at].is_word() && items[at + 1].is("!") {
                    within.entry(name.clone()).or_default().insert(word(&items[at]).to_string());
                }
            }
        }
    }
    loop {
        let size: usize = found.values().map(BTreeSet::len).sum();
        for (name, others) in &within {
            let more: Vec<String> = others.iter().filter_map(|other| found.get(other)).flatten().cloned().collect();
            found.entry(name.clone()).or_default().extend(more);
        }
        if size == found.values().map(BTreeSet::len).sum::<usize>() {
            return found;
        }
    }
}

/// The files that can hold the module above the one of this file.
fn above(file: &str) -> Vec<String> {
    let (folder, own) = file.rsplit_once('/').unwrap_or(("", file));
    let folder = if own == "mod.rs" { folder.rsplit_once('/').map_or("", |(up, _)| up) } else { folder };
    if folder.is_empty() { vec!["lib.rs".into(), "main.rs".into()] } else { vec![format!("{folder}/mod.rs"), format!("{folder}.rs")] }
}

impl Paths {
    fn new(read: &[(&str, Vec<Token>)]) -> Paths {
        let mut found = Paths { wrappers: wrappers(read), called: called_in_macros(read), ..Paths::default() };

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
            found.declared.insert(name.to_string(), after(items, "mod").into_iter().collect());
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
            for at in (0..items.len()).filter(|&i| is_import(items, i)) {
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
        found.passed = found.passes(read);
        found
    }

    fn passes(&self, read: &[(&str, Vec<Token>)]) -> BTreeMap<String, BTreeSet<String>> {
        let mut passed: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (file, items) in read {
            for at in (0..items.len()).filter(|&i| is_import(items, i)) {
                let end = (at..items.len()).find(|&i| items[i].is(";")).unwrap_or(items.len());
                for part in parts(items, at + 1, end) {
                    let path: Vec<&str> = part.path.iter().filter(|t| t.is_word()).map(|t| word(t)).rev().collect();
                    let [name, back @ ..] = &path[..] else { continue };
                    if path.contains(&"as") || !self.leads_to_module(file, back, name, &BTreeSet::new()) {
                        continue;
                    }
                    let of_file = passed.entry(file.to_string()).or_default();
                    if part.name == "*" {
                        of_file.extend(self.files_of(name).filter_map(|file| self.declared.get(file)).flatten().cloned());
                    } else {
                        of_file.insert(name.to_string());
                    }
                }
            }
        }
        passed
    }

    /// The files that can hold a module of this name.
    fn files_of<'b>(&'b self, name: &'b str) -> impl Iterator<Item = &'b String> {
        self.names_of.iter().filter(move |(_, names)| names.contains(name)).map(|(file, _)| file)
    }

    /// The names that `use name::*` could bring another crate, or more: all that its files say `pub` of, and what they pass on in turn.
    fn all_of(&self, name: &str, read: &[(&str, Vec<Token>)]) -> BTreeSet<String> {
        let (mut found, mut seen, mut waiting) = (BTreeSet::new(), BTreeSet::new(), vec![name.to_string()]);
        while let Some(name) = waiting.pop() {
            if !seen.insert(name.clone()) {
                continue;
            }
            for file in self.files_of(&name) {
                let Some((_, items)) = read.iter().find(|(of, _)| of == file) else { continue };
                // `pub(crate)` is for this crate alone.
                for at in (0..items.len()).filter(|&i| items[i].is("pub") && !is(items, i + 1, "(")) {
                    let name = (at + 1..items.len()).find(|&i| !items[i].is_in(&DEFINE) && items[i].kind != Kind::Text);
                    // Not the field of a struct, which nobody imports.
                    found.extend(
                        name.filter(|&i| items[i].is_word() && !items[i].is("use") && !(i == at + 1 && is(items, i + 1, ":")))
                            .map(|i| word(&items[i]).to_string()),
                    );
                }
                for at in (0..items.len()).filter(|&i| is_import(items, i) && i > 0 && items[i - 1].is("pub")) {
                    let end = (at..items.len()).find(|&i| items[i].is(";")).unwrap_or(items.len());
                    for part in parts(items, at + 1, end) {
                        if part.name != "*" {
                            found.insert(part.name.to_string());
                        } else if let Some(last) = part.path.iter().rev().find(|t| t.is_word()) {
                            waiting.push(word(last).to_string());
                        }
                    }
                }
            }
        }
        found
    }

    fn is_own(&self, head: &str) -> bool {
        ["crate", "self", "super"].contains(&head) || self.modules.contains(head)
    }

    fn declares(&self, here: &str, name: &str) -> bool {
        self.declared.get(here).is_some_and(|names| names.contains(name))
    }

    /// Whether a path in `here`, given from its last word to its first, leads to a file that declares this module.
    fn leads_to_module(&self, here: &str, path: &[&str], name: &str, gone: &BTreeSet<(String, String)>) -> bool {
        let has = |file: &str| {
            // A module that goes takes the `use` of it along.
            let passes = || self.passed.get(file).is_some_and(|names| names.contains(name)) && !gone.iter().any(|(_, module)| module == name);
            self.declares(file, name) && !gone.iter().any(|(of, module)| of == file && module == name) || passes()
        };
        let knows = |head: &str| self.declares(here, head) || self.passed.get(here).is_some_and(|names| names.contains(head));
        match path {
            [] | ["self"] => has(here),
            // From a module inside a file, the first of them is the file itself.
            path if path.iter().all(|word| *word == "super") => {
                let mut files = vec![here.to_string()];
                path.iter().any(|_| {
                    let found = files.iter().any(|file| has(file));
                    files = files.iter().flat_map(|file| above(file)).collect();
                    found
                }) || files.iter().any(|file| has(file))
            }
            ["crate"] => self.declared.keys().any(|file| !file.contains('/') && has(file)),
            [.., head] if !["crate", "self", "super"].contains(head) && !knows(head) => false,
            [from, ..] => self.files_of(from).any(|file| has(file)),
        }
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

/// Whether this is in what a macro gets.
fn is_given(items: &[Token], at: usize) -> bool {
    let (mut depth, mut i) = (0, at);
    while i > 0 {
        i -= 1;
        if items[i].is_in(&[")", "]", "}"]) {
            depth += 1;
        } else if items[i].is_in(&["(", "[", "{"]) {
            if depth == 0 && i > 1 && items[i - 1].is("!") && items[i - 2].is_word() {
                return true;
            }
            depth = 0.max(depth - 1);
        }
    }
    false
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

/// What goes of a `use` when these parts of it do. A group without any left goes with its path, which leads nowhere now.
fn emptied(items: &[Token], start: usize, end: usize, going: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let (mut found, mut at) = (vec![], start);
    while at < end {
        let mut stop = at;
        while stop < end && !items[stop].is(",") {
            stop = if items[stop].is("{") { closing(items, stop) } else { stop } + 1;
        }
        if let Some(group) = (at..stop).find(|&i| items[i].is("{")) {
            let inside = parts(items, at, stop);
            if !inside.is_empty() && inside.iter().all(|part| going.contains(&(part.start, part.end))) {
                found.push((at, stop));
            } else {
                found.extend(emptied(items, group + 1, closing(items, group), going));
            }
        } else if going.contains(&(at, stop)) {
            found.push((at, stop));
        }
        at = stop + 1;
    }
    found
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
    /// The words that macros get, which can name an item, by the macro.
    given: BTreeMap<String, BTreeSet<String>>,
    /// The macros that write a trait with a name that they get, themselves or through another.
    make_traits: BTreeSet<String>,
    /// Its macros, which `#[macro_use]` brings in without a path.
    macros: BTreeSet<String>,
}

impl Names {
    /// Whether the last word of a path is no trait as far as the sources show. A trait's methods would have to go too.
    fn is_no_trait(&self, words: &[&str], name: &str) -> bool {
        let is_constant = name.len() > 1 && !name.chars().any(char::is_lowercase);
        let is_variant = words.iter().position(|w| *w == name).is_some_and(|at| at > 0 && is_upper(words[at - 1]));
        self.items.contains(name) || is_constant || is_variant || self.is_only_given(name)
    }

    /// Whether macros get this name, and none of them could make it a trait.
    fn is_only_given(&self, name: &str) -> bool {
        let mut by = self.given.iter().filter(|(_, given)| given.contains(name)).map(|(by, _)| by).peekable();
        by.peek().is_some() && by.all(|by| !self.make_traits.contains(by))
    }
}

fn names(sources: &[Source]) -> Names {
    let mut found = Names { brought: brought(sources), ..Names::default() };
    let mut calls: BTreeSet<(String, String)> = BTreeSet::new();
    for (_, text) in sources {
        let items = tokens(text);
        for (name, range, is_body) in macros(&items) {
            let within = &items[range];
            if !is_body {
                found.given.entry(name.to_string()).or_default().extend(within.iter().filter(|t| t.is_word()).map(|t| word(t).to_string()));
                continue;
            }
            if within.windows(2).any(|w| w[0].is("trait") && w[1].is("$")) {
                found.make_traits.insert(name.to_string());
            }
            calls.extend(within.windows(2).filter(|w| w[1].is("!") && w[0].is_word()).map(|w| (name.to_string(), word(&w[0]).to_string())));
        }
        // An attribute that isn't Rust's own is a macro too.
        for at in (0..items.len().saturating_sub(2)).filter(|&i| items[i].is("#") && items[i + 1].is("[") && !KNOWN.contains(&word(&items[i + 2]))) {
            let words = items[at + 2..closing(&items, at + 1).min(items.len())].iter().filter(|t| t.is_word());
            found.given.entry("#".to_string()).or_default().extend(words.map(|t| word(t).to_string()));
        }
        // `use std::io; pub use io::Error;`
        let of_std: BTreeSet<&str> =
            items.windows(5).filter(|w| w[0].is("use") && STD.contains(&word(&w[1])) && w[2].is("::") && w[4].is(";")).map(|w| word(&w[3])).collect();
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
                    matches!(words[..], [head, .., name] if (STD.contains(&head) || of_std.contains(head)) && !is_trait(name) && !YET_TRAITS.contains(&name))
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
    loop {
        let more: Vec<String> =
            calls.iter().filter(|(by, of)| found.make_traits.contains(of) && !found.make_traits.contains(by)).map(|(by, _)| by.clone()).collect();
        if more.is_empty() {
            break;
        }
        found.make_traits.extend(more);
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
        for at in (0..items.len()).filter(|&i| is_import(items, i)) {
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
    let rules = Rules { others, read: RefCell::default(), types: RefCell::default(), places: RefCell::default() };
    let known = missing.iter().map(|(name, sources)| (name.clone(), names(sources))).collect();
    let mut lost = before;
    lost.imports.clear();
    lost.names.extend(missing.iter().map(|(name, _)| name.clone()));
    let read: Vec<(&str, Vec<Token>)> = files.iter().map(|(name, text)| (*name, tokens(text))).collect();
    lost.follow(&read);
    lost.follow_traits(&read);
    let own = own_traits(&read);
    let paths = Paths::new(&read);
    let of: Vec<&[Token]> = read.iter().map(|(_, items)| items.as_slice()).collect();
    if *lost.given == Given::default() {
        lost.given = Arc::new(Given::new(files.iter().map(|(_, text)| *text), [].into_iter()));
    }
    let heard = Heard::new(&read);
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
                heard: &heard,
                of: None,
                settled,
                call: 0,
                within: 0,
                hidden: false,
                lost,
                cuts: vec![],
                asides: vec![],
                words: RefCell::default(),
            };
            walk.lose_docs();
            walk.all(split(items, 0, items.len()), None)?;
            cuts.push((name.to_string(), walk.cuts));
            asides.extend(walk.asides.into_iter().map(|at| (name.to_string(), at)));
            words.extend(walk.words.into_inner().into_iter().map(|(at, word)| ((name.to_string(), at), word)));
            lost = walk.lost;
        }
        if !lost.gone.is_empty() {
            let needed = needing(&of, &mut lost.gone, &lost.given);
            lost.needed.extend(needed);
        }
        let same = size == lost.size();
        if same && settled {
            return Ok(Found { lost, cuts, asides, words });
        }
        settled = same;
    }
}

/// How deep a macro may call others, or itself, as in `rustc`.
const DEEPEST: usize = 128;

/// The files with macros of other crates, each read once.
struct Rules<'a> {
    others: &'a dyn Fn(&str) -> Vec<Source>,
    read: RefCell<BTreeMap<String, Rc<Vec<Vec<Token>>>>>,
    types: RefCell<BTreeMap<String, Rc<Kinds>>>,
    /// Where each file has a `macro_rules`, by where its words are in memory. They all stay there as long as this does.
    places: RefCell<HashMap<*const Token, Rc<Vec<usize>>>>,
}

impl Rules<'_> {
    /// What the names of a missing crate are, without those of the crates that it uses.
    fn types(&self, library: &str, missing: &Missing) -> Rc<Kinds> {
        if let Some(found) = self.types.borrow().get(library) {
            return found.clone();
        }
        let sources = get(missing, library).map(Vec::as_slice).unwrap_or_default();
        let first = sources.first().map(|(of, _)| of.as_str());
        let files: Vec<Vec<Token>> = sources.iter().filter(|(of, _)| Some(of.as_str()) == first).map(|(_, text)| tokens(text)).collect();
        let found = Kinds::of(&files.iter().map(Vec::as_slice).collect::<Vec<_>>());
        self.types.borrow_mut().entry(library.to_string()).or_insert(Rc::new(found)).clone()
    }

    /// Where this file defines a macro.
    fn places(&self, items: &[Token]) -> Rc<Vec<usize>> {
        let find = || Rc::new((0..items.len()).filter(|&i| items[i].is("macro_rules")).collect());
        self.places.borrow_mut().entry(items.as_ptr()).or_insert_with(find).clone()
    }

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

/// Types of `std` that only one method gives. Rattle takes both for one type, so an impl for each overlaps.
const FROM_ONE_CALL: [(&str, &str); 2] = [("DebugList", "debug_list"), ("DebugSet", "debug_set")];

type Uses<'a> = BTreeMap<&'a str, (&'a str, &'a str)>;

/// What the `use`s and macros of a crate say, read once.
struct Heard<'a> {
    /// By file, for each name that a `use` gives, the first word of its path, and the name that it has there.
    uses: Vec<(&'a str, Uses<'a>)>,
    /// The macros that these files define.
    macros: BTreeSet<&'a str>,
    /// The crates that `use other::*` or `#[macro_use]` can bring macros from.
    crates: BTreeSet<&'a str>,
    /// The same for each file by itself: a `use other::*` gives names only in its own file, and `#[macro_use]` gives macros in all.
    crates_in: BTreeMap<&'a str, BTreeSet<&'a str>>,
    /// How often these files define a `struct`, `enum` or `union` of a name, and the other names that they give to types.
    types: Kinds,
    /// The same for each file by itself.
    types_in: BTreeMap<&'a str, Kinds>,
    /// The types that a file defines outside of all braces, if it has no module in braces. Each name there means that type in all of the file:
    /// what a file defines comes before what a `use other::*` gives it.
    top_in: BTreeMap<&'a str, BTreeSet<&'a str>>,
    /// All words in these files that `FROM_ONE_CALL` has, with how often each is there.
    said: BTreeMap<&'a str, usize>,
}

/// How often each name is a type of its own, and which names stand for another type or a value.
#[derive(Clone, Default)]
struct Kinds {
    made: BTreeMap<String, usize>,
    other: BTreeSet<String>,
    /// Those that `type` or `as` gives, which can stand for a number's type.
    aliases: BTreeSet<String>,
}

impl Kinds {
    fn add(&mut self, items: &[Token], modules: &BTreeSet<&str>) {
        // `pub use std::time::Instant`, next to a `struct Instant` for another system.
        for i in (0..items.len()).filter(|&i| is_import(items, i)) {
            let end = (i..items.len()).find(|&j| items[j].is(";")).unwrap_or(items.len());
            let is_own =
                |part: &Part| part.path.iter().find(|t| t.is_word()).is_some_and(|t| t.is_in(&["crate", "self", "super"]) || modules.contains(word(t)));
            for part in parts(items, i + 1, end) {
                let is_renamed = part.path.iter().any(|t| t.is("as"));
                if is_renamed {
                    self.aliases.insert(part.name.to_string());
                }
                if is_renamed || !is_own(&part) {
                    self.other.insert(part.name.to_string());
                }
            }
        }
        let mut i = 0;
        while i + 1 < items.len() {
            let starts = i == 0 || items[i - 1].is_in(&[";", "{", "}", "]", "unsafe", "default", "pub", ")", "auto"]);
            if starts && items[i].is_in(&["impl", "trait"]) {
                // What an impl calls `Error` is no name for others.
                i = (i..items.len()).find(|&j| items[j].is_in(&["{", ";"])).map_or(items.len(), |j| if items[j].is("{") { closing(items, j) } else { j });
            } else if items[i].is_in(&["struct", "enum", "union"]) && items[i + 1].is_word() {
                *self.made.entry(word(&items[i + 1]).to_string()).or_default() += 1;
            } else if items[i].is_in(&["type", "const", "static"]) && items[i + 1].is_word() && !(i > 0 && items[i - 1].is_in(&["<", ","])) {
                self.other.insert(word(&items[i + 1]).to_string());
                if items[i].is("type") {
                    self.aliases.insert(word(&items[i + 1]).to_string());
                }
            }
            i += 1;
        }
    }

    fn of(files: &[&[Token]]) -> Kinds {
        let modules = files.iter().flat_map(|items| items.windows(2).filter(|w| w[0].is("mod")).map(|w| w[1].text.as_str())).collect();
        let mut found = Kinds::default();
        files.iter().for_each(|items| found.add(items, &modules));
        found
    }

    /// Whether this name could be a type.
    fn has(&self, name: &str) -> bool {
        self.made.contains_key(name) || self.other.contains(name)
    }

    /// Whether this name is a type of its own, and only that.
    fn is_sure(&self, name: &str) -> bool {
        self.made.get(name) == Some(&1) && !self.other.contains(name)
    }
}

/// The types that these tokens define outside of all braces, or none if a module is written out among them.
fn top_types(items: &[Token]) -> BTreeSet<&str> {
    let has_module = items.windows(3).any(|w| w[0].is("mod") && w[1].is_word() && w[2].is("{"));
    let (mut found, mut i) = (BTreeSet::new(), 0);
    while !has_module && i + 1 < items.len() {
        if items[i].is_in(&["{", "(", "["]) {
            i = closing(items, i);
        } else if items[i].is_in(&["struct", "enum", "union"]) && items[i + 1].is_word() {
            found.insert(word(&items[i + 1]));
        }
        i += 1;
    }
    found
}

impl<'a> Heard<'a> {
    fn new(read: &'a [(&'a str, Vec<Token>)]) -> Heard<'a> {
        let from = |part: &Part<'a>| {
            let words: Vec<&'a str> = part.path.iter().filter(|t| t.is_word()).map(|t| word(t)).collect();
            let source = if words.len() > 2 && words[words.len() - 2] == "as" { words.len() - 3 } else { words.len().checked_sub(1)? };
            Some((words[0], words[source]))
        };
        let uses = |items: &'a [Token]| {
            let mut found = BTreeMap::new();
            for i in (0..items.len()).filter(|&i| is_import(items, i)) {
                let end = (i..items.len()).find(|&j| items[j].is(";")).unwrap_or(items.len());
                for part in parts(items, i + 1, end) {
                    if let Some(from) = from(&part) {
                        found.entry(part.name).or_insert(from);
                    }
                }
            }
            found
        };
        let heads = |items: &'a [Token]| {
            let globs = (1..items.len()).filter(|&i| items[i].is("*") && items[i - 1].is("::"));
            globs.filter_map(|i| items[..i].iter().rposition(|t| t.is("use"))).filter_map(|i| items[i + 1..].iter().find(|t| t.is_word())).map(word)
        };
        let crates = read.iter().flat_map(|(_, items)| with_macros(items).chain(heads(items)));
        let with_all: BTreeSet<&str> = read.iter().flat_map(|(_, items)| with_macros(items)).collect();
        let crates_in = read.iter().map(|(file, items)| (*file, heads(items).chain(with_all.iter().copied()).collect())).collect();
        let macros = read.iter().flat_map(|(_, items)| items.windows(3).filter(|w| w[0].is("macro_rules")).map(|w| w[2].text.as_str()));
        let types = Kinds::of(&read.iter().map(|(_, items)| items.as_slice()).collect::<Vec<_>>());
        let mut said = BTreeMap::new();
        let asked = |t: &&Token| FROM_ONE_CALL.iter().any(|(name, call)| t.is(name) || t.is(call));
        for token in read.iter().flat_map(|(_, items)| items.iter()).filter(asked) {
            *said.entry(token.text.as_str()).or_default() += 1;
        }
        let types_in = read.iter().map(|(file, items)| (*file, Kinds::of(&[items]))).collect();
        let top_in = read.iter().map(|(file, items)| (*file, top_types(items))).collect();
        Heard {
            types,
            types_in,
            top_in,
            said,
            uses: read.iter().map(|(file, items)| (*file, uses(items))).collect(),
            macros: macros.collect(),
            crates: crates.collect(),
            crates_in,
        }
    }
}

/// The crates that `#[macro_use] extern crate other;` brings in.
fn with_macros(items: &[Token]) -> impl Iterator<Item = &str> {
    let is_so = |i: usize| {
        items[i].is("extern") && is(items, i + 1, "crate") && items[..i].iter().rev().take_while(|t| !t.is_in(&[";", "}"])).any(|t| t.is("macro_use"))
    };
    (0..items.len()).filter(move |&i| is_so(i)).filter_map(|i| items.get(i + 2)).map(word)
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
    heard: &'a Heard<'a>,
    /// The type of the impl that we are in, if it is of no trait and has a plain name.
    of: Option<String>,
    settled: bool,
    /// Where the outermost of the calls that we are in stands in the file.
    call: usize,
    /// How many calls of macros we are in, all of which go with what they write.
    within: usize,
    /// Whether we are in a module that such a call writes. What it imports for itself is no loss to others.
    hidden: bool,
    lost: Lost,
    cuts: Vec<(usize, usize)>,
    asides: Vec<usize>,
    words: RefCell<BTreeMap<usize, String>>,
}

impl<'a> Walk<'a> {
    fn cut(&mut self, first: usize, last: usize) {
        for i in (first..last).filter(|&i| self.items[i].is("mod") && self.items[i + 1].is_word()) {
            self.lost.modules.insert((self.file.to_string(), word(&self.items[i + 1]).to_string()));
        }
        // With the comments before it, since a macro would take one for an attribute.
        let start = if first > 0 { self.items[first - 1].end } else { 0 };
        self.cuts.push((start, self.items[last].end));
    }

    /// `#[doc = other::call!()]` only writes words.
    fn lose_docs(&mut self) {
        let items = self.items;
        for i in (0..items.len()).filter(|&i| items[i].is("#")) {
            let open = i + if is(items, i + 1, "!") { 2 } else { 1 };
            if is(items, open, "[") && is(items, open + 1, "doc") && self.loses(open + 2, closing(items, open)) {
                self.cut(i, closing(items, open));
            }
        }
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
        if is(items, i + 1, "::") && !is(items, i + 2, "<") && self.is_own_module(name, &path) {
            return false;
        }
        let head = path.last().copied().unwrap_or("");
        if follows("::") && path.is_empty() && !(i > 1 && items[i - 2].is(">")) {
            return self.is_missing(name); // `::other`
        }
        if is(items, i + 1, "!") && !is(items, i + 2, "=") {
            let calls_lost = |methods: &BTreeSet<String>| self.imports().any(|each| !each.methods.is_disjoint(methods));
            if self.lost.macros.contains(name) || self.paths.called.get(name).is_some_and(calls_lost) {
                return true;
            }
        }
        // `call!(name, x)` can hand a macro on by its name.
        if self.lost.macros.contains(name) && !is_member && path.is_empty() && is_given(items, i) {
            return true;
        }
        if !is_member && !follows("fn") && self.lost.given.loses_function(&self.lost.needed, name) {
            return true;
        }
        let in_file = |file: &String| self.loses_name_in(file, name, &path);
        if !is_member && self.wide.get(&i).map_or_else(|| self.loses_name(name, &path), |files| files.iter().any(in_file))
            || path.iter().any(|from| self.lost.outside.get(*from).is_some_and(|gone| gone.contains(name)))
        {
            return true;
        }
        // A field isn't a method, and neither is the end of a range. A macro can hand on the arguments of a call.
        let is_called = ["(", "::", "$"].iter().any(|sign| is(items, i + 1, sign));
        if !(is_member && is_called || follows("::") && !self.is_in_crate(i)) {
            return false;
        }
        let of = if follows("::") && i > 1 { word(&items[i - 2]) } else { "" };
        if STD.contains(&head) && !is_upper(of) && !self.paths.declares(self.file, head) {
            return false; // a function in a module of `std`
        }
        // A trait's own bodies have no such type.
        let of = if of == "Self" { self.of.as_deref().unwrap_or(of) } else { of };
        let is_plain = is_upper(of) && of != "Self" && !self.paths.aliases.contains(of);
        // `$Of::name` and `Self::Of::name` can be of any type.
        let is_sure =
            is_plain && !(i > 2 && items[i - 3].is("$")) && !(i > 3 && items[i - 3].is("::") && !(items[i - 4].is_word() && !is_upper(word(&items[i - 4]))));
        let sure = is_sure.then_some(of);
        (self.lost.methods.contains(name) || self.lost.given.loses(&self.lost.needed, sure, name)) && !self.is_of_a_bound(of, name)
            || self.lost.traits.values().any(|methods| methods.contains(name))
            || self.imports().any(|each| each.methods.contains(name))
            || self.lost.inside.methods.contains(name)
            || self.lost.own_methods.iter().chain(&self.lost.inside.own_methods).any(|(owner, method)| method == name && (!is_plain || owner == of))
    }

    /// Whether `of::name` is `T::eq` or the like, with a parameter `T`. That always means the trait of its bound, whatever types lose it.
    fn is_of_a_bound(&self, of: &str, name: &str) -> bool {
        let is_known = |from: &&str| ["std", "core", "alloc"].contains(from) || self.paths.is_own(from) || is_upper(from) && self.heard.types.has(from);
        let is_parameter =
            || is_upper(of) && of != "Self" && !self.heard.types.has(of) && self.imported(of).is_none() && self.heard.crates.iter().all(is_known);
        let is_std = OPERATORS.iter().chain(&BY_METHOD).any(|(_, methods)| methods.contains(&name));
        is_std && is_parameter() && !self.own.values().any(|methods| methods.contains(name))
    }

    /// Whether the word at `i` comes right after the name of another crate, which has no methods, as in `other::name`.
    fn is_in_crate(&self, i: usize) -> bool {
        let items = self.items;
        let [from] = before_in_path(items, i)[..] else { return false };
        let is_import =
            (0..i).rev().map(|at| &items[at]).find(|t| !(t.is_word() && !t.is("use") || t.is_in(&["::", "{", "}", ",", "*"]))).is_some_and(|t| t.is("use"));
        let is_other = is_import || self.imported(from).is_none() && !self.heard.types.has(from);
        self.lost.outside.contains_key(from) && is_other && !self.paths.declares(self.file, from) && !(i > 2 && items[i - 3].is_in(&["$", "::"]))
    }

    /// Whether a name is lost, with the words before it in its path, the nearest first.
    fn loses_name(&self, name: &str, path: &[&str]) -> bool {
        self.loses_name_in(self.file, name, path)
    }

    fn loses_name_in(&self, here: &str, name: &str, path: &[&str]) -> bool {
        if path.last().is_some_and(|head| STD.contains(head) && !self.lost.names.contains(*head) && !self.paths.declares(here, head)) {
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

    /// Whether the path that ends at `i` is lost.
    fn loses_path_to(&self, i: usize) -> bool {
        let is_end = self.items[i].is_word() && !(is(self.items, i + 1, "::") && self.items.get(i + 2).is_some_and(|t| t.is_word()));
        is_end && (0..=before_in_path(self.items, i).len()).any(|back| self.loses(i - 2 * back, i - 2 * back + 1))
    }

    /// Whether this name is only ever a type of its own, and each file that defines one of that name has lost it.
    fn loses_each(&self, name: &str) -> bool {
        let defines = |items: &[Token]| items.windows(2).any(|w| w[0].is_in(&["struct", "enum", "union"]) && w[1].is_word() && word(&w[1]) == name);
        let mut here = self.read.iter().filter(|(_, items)| defines(items)).peekable();
        here.peek().is_some() && !self.heard.types.other.contains(name) && here.all(|(file, _)| self.loses_name_in(file, name, &[]))
    }

    /// Whether the word at `i` is lost, and surely a type of its own. Then nothing that stays has a value of it.
    /// An alias, or a constant, can also be another name for something that stays.
    fn loses_type(&self, i: usize) -> bool {
        let (items, name) = (self.items, word(&self.items[i]));
        if !self.loses_path_to(i) {
            return false;
        }
        let path = before_in_path(items, i);
        // `use Kind::*` only gives the variants of an enum.
        let is_enum = |name: &str| is_upper(name) && self.heard.types.has(name);
        let is_known = |from: &&str| ["std", "core", "alloc"].contains(from) || self.paths.is_own(from) || is_enum(from);
        // Where this file has the type itself, it doesn't matter what others mean by the name.
        let brings = self.heard.uses.iter().any(|(file, uses)| *file == self.file && uses.contains_key(name));
        let has = || self.heard.types_in.get(self.file).is_some_and(|here| here.is_sure(name));
        if self.within == 0 && path.is_empty() && !brings && has() {
            // Only what this file can see could give the type another name here.
            return self.heard.top_in.get(self.file).is_some_and(|top| top.contains(name))
                || self.heard.crates_in.get(self.file).is_none_or(|here| here.iter().all(is_known));
        }
        let imported = self.imported(name).filter(|_| path.is_empty());
        let (from, source) = imported.or_else(|| Some((*path.last()?, name))).unwrap_or(("crate", name));
        if get(self.missing, from).is_some() {
            return self.rules.types(from, self.missing).is_sure(source);
        }
        self.paths.is_own(from) && self.heard.crates.iter().all(is_known) && (self.heard.types.is_sure(source) || self.loses_each(source))
    }

    /// Whether something here is lost that could be another name for a number's type.
    fn hides_bare(&self, start: usize, end: usize) -> bool {
        (start..end).any(|i| self.loses_path_to(i) && !self.loses_type(i))
    }

    /// Whether a number could turn out to be of a type that is named here.
    fn could_be_bare(&self, start: usize, end: usize) -> bool {
        self.items[start..end].iter().any(|t| t.is_in(&FALLBACK) || t.is_word() && self.heard.types.aliases.contains(word(t)))
    }

    fn loses_path(&self, path: &[&str]) -> bool {
        let before = |at: usize| path[..at].iter().rev().copied().collect::<Vec<_>>();
        path.iter().enumerate().any(|(at, name)| {
            self.loses_name(name, &before(at))
                && !(self.is_own_module(name, &before(at)) && (path.get(at + 1).is_some_and(|next| *next != "as") || self.opens(path.last().unwrap_or(name))))
        })
    }

    /// Whether a `use` of something that is lost also brings in a module of that name, which a path goes through.
    fn brings_module(&self, path: &[&str]) -> bool {
        let path = &path[..path.iter().position(|w| *w == "as").unwrap_or(path.len())];
        let Some((name, head)) = path.split_last() else { return false };
        let back: Vec<&str> = head.iter().rev().copied().collect();
        if self.within > 0 || !self.paths.leads_to_module(self.file, &back, name, &self.lost.modules) || head.iter().any(|part| self.loses_name(part, &[])) {
            return false;
        }
        // `here::name::..`, in any file
        let is_here = |t: &Token| self.paths.names_of.get(self.file).is_some_and(|names| names.contains(&t.text));
        let goes_through = |items: &[Token], i: usize| {
            items[i].is(name) && is(items, i + 1, "::") && !is(items, i + 2, "<") && i > 1 && items[i - 1].is("::") && is_here(&items[i - 2])
        };
        self.read.iter().any(|(_, items)| (0..items.len()).any(|i| goes_through(items, i)))
    }

    /// Whether this file has a path that begins with this name, so that an import of it brings in a module.
    fn opens(&self, name: &str) -> bool {
        (0..self.items.len())
            .any(|i| self.items[i].is(name) && is(self.items, i + 1, "::") && !is(self.items, i + 2, "<") && !(i > 0 && self.items[i - 1].is_in(&["::", "."])))
    }

    /// Whether a word in a path is a module of this crate, and not something that was lost and has the same name.
    fn is_own_module(&self, name: &str, path: &[&str]) -> bool {
        let is_lost_here = || self.lost.names.contains(name) || self.lost.imports.get(self.file).is_some_and(|each| each.names.contains(name));
        self.within == 0 && self.paths.leads_to_module(self.file, path, name, &self.lost.modules) && !is_lost_here()
    }

    /// Whether a call of this macro at `call` can only mean the one in this file.
    fn is_sure(&self, name: &str, call: usize) -> bool {
        self.read.iter().find(|(file, _)| *file == self.file).is_some_and(|(_, items)| sure(items, name, call, false).is_some())
    }

    /// Whether a call of a macro of this name, which this crate has, could also mean one that another crate brings in.
    fn is_theirs_too(&self, name: &str) -> bool {
        if !self.heard.macros.contains(name) {
            return false;
        }
        let gives = |items: &Vec<Token>| items.windows(3).any(|w| w[0].is("macro_rules") && w[2].is(name));
        self.imported(name).is_some_and(|(from, source)| source == name && !self.paths.is_own(from))
            || self.heard.crates.iter().any(|library| !self.paths.is_own(library) && self.rules.of(library, self.missing).iter().any(gives))
    }

    /// What a call of a macro writes, for each macro that it could mean. None if we can't tell.
    fn made_by(&self, path: &[&str], name: &str, given: &[Token], call: &Item) -> Option<Vec<Vec<Token>>> {
        // `use crate::__call as call;`
        let imported = self.imported(name).filter(|(_, source)| path.is_empty() && source != &name);
        let is_rules =
            |items: &[Token], i: usize, name: &str| items[i].is("macro_rules") && items.get(i + 2).is_some_and(|t| t.is(name)) && i + 3 < items.len();
        // The import can be another file's, and then a macro of this name counts too.
        // So does another crate's, if the import doesn't rename it.
        let is_here_too = imported.is_some() && self.heard.macros.contains(name);
        let too = is_here_too.then_some(name);
        let (path, name) = match imported {
            Some((from, source)) if self.paths.is_own(from) => (&[][..], source),
            Some((from, source)) => (&[from][..], source),
            None => (path, name),
        };
        let of = |items: &[Token], home: &str| -> Vec<Option<Vec<Token>>> {
            let is_one = |i: &usize| is_rules(items, *i, name) || home == "crate" && too.is_some_and(|name| is_rules(items, *i, name));
            self.rules.places(items).iter().copied().filter(is_one).map(|i| expanded(&arms(items, i + 3)?, given, home)).collect()
        };
        let is_ours = path.last().is_none_or(|head| self.paths.is_own(head));
        let (here, elsewhere): (Vec<_>, Vec<_>) = self.read.iter().filter(|_| is_ours || too.is_some()).partition(|(file, _)| *file == self.file);
        let [here, elsewhere] = [here, elsewhere].map(|files| files.into_iter().flat_map(|(_, items)| of(items, "crate")).collect::<Vec<_>>());
        // Two files can each have one of that name. If it could be either, we lose what both write.
        let is_from_here = !here.is_empty() && here.iter().all(Option::is_some);
        let outer = if self.within == 0 { call.at } else { self.call };
        let is_sure = is_from_here && imported.is_none() && !elsewhere.is_empty() && self.is_sure(name, outer);
        let is_theirs_too = path.is_empty() && self.is_theirs_too(name) && !(is_from_here && self.is_sure(name, outer));
        let elsewhere = if is_sure { vec![] } else { elsewhere };
        let mut all: Vec<_> = here.into_iter().chain(elsewhere.into_iter().filter(|made| !is_from_here || made.is_some())).collect();
        if is_theirs_too {
            // Which one it is, we can't tell.
            return None;
        }
        if all.is_empty() || !is_ours {
            // `other::call!`, or `use other::call;` first.
            if let Some(library) = path.last().copied().or_else(|| Some(self.imported(name)?.0)) {
                let theirs: Vec<_> = self.rules.of(library, self.missing).iter().flat_map(|items| of(items, library)).collect();
                all.extend(if theirs.is_empty() && !all.is_empty() { vec![None] } else { theirs });
            }
            // Or `#[macro_use] extern crate other;`.
            if all.is_empty() && path.is_empty() {
                let brought: BTreeSet<&str> = self.read.iter().flat_map(|(_, items)| with_macros(items)).collect();
                all = brought
                    .iter()
                    .flat_map(|library| self.rules.of(library, self.missing).iter().flat_map(|items| of(items, library)).collect::<Vec<_>>())
                    .collect();
            }
        }
        let made: Option<Vec<Vec<Token>>> = all.into_iter().collect();
        made.filter(|made| !made.is_empty() && self.within < DEEPEST)
    }

    /// Lose what a call of a macro of this crate writes, as if it stood here.
    fn lose_made(&mut self, path: &[&str], name: &str, given: &[Token], call: &Item, in_impl: bool) -> bool {
        let Some(made) = self.made_by(path, name, given, call) else { return false };
        let outer = if self.within == 0 { call.at } else { self.call };
        let before = self.lost.clone();
        for items in &made {
            let mut walk = Walk {
                items,
                quiet: &quiet(items),
                wide: &BTreeMap::new(),
                of: self.of.clone(),
                call: outer,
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
        true
    }

    /// Lose only some of the items that a macro gets, if it writes each by itself: `f! { fn a() { .. } fn b() { .. } }`.
    /// It does if the call writes the same as one call for each item does, one after the other, with all of them and with those that stay.
    fn lose_parts(&mut self, call: &Item, bang: usize, in_impl: bool) -> bool {
        let (items, end) = (self.items, closing(self.items, bang + 1).min(call.end));
        if self.within > 0 || !call.attributes.is_empty() || self.loses(call.start, bang + 1) || self.refuses(call.start, bang + 1) {
            return false;
        }
        let parts = split(items, bang + 2, end);
        let (gone, stay): (Vec<&Item>, Vec<&Item>) =
            parts.iter().partition(|part| self.loses(part.first, part.end + 1) || self.refuses(part.first, part.end + 1));
        if gone.is_empty() || stay.is_empty() {
            return false;
        }
        let (path, name) = (before_in_path(items, bang - 1), word(&items[bang - 1]));
        let texts = |made: Vec<Vec<Token>>| made.into_iter().map(|each| each.into_iter().map(|t| t.text).collect()).collect::<Vec<Vec<String>>>();
        let writes = |given: &[Token]| self.made_by(&path, name, given, call).map(texts);
        let is_each_alone = |some: &[&Item]| {
            let given: Vec<Token> = some.iter().flat_map(|part| items[part.first..part.end + 1].iter().cloned()).collect();
            let alone: Option<Vec<_>> = some.iter().map(|part| writes(&items[part.first..part.end + 1])).collect();
            let joined = alone.filter(|alone| alone.windows(2).all(|two| two[0].len() == two[1].len()));
            let joined = joined.map(|alone| (0..alone[0].len()).map(|i| alone.iter().flat_map(|made| made[i].clone()).collect()).collect::<Vec<Vec<String>>>());
            joined.is_some() && joined == writes(&given)
        };
        let first = parts.first().is_none_or(|part| part.first == bang + 2);
        if !first || !is_each_alone(&parts.iter().collect::<Vec<_>>()) || !is_each_alone(&stay) {
            return false;
        }
        let before = self.lost.clone();
        for part in &gone {
            if !self.lose_made(&path, name, &items[part.first..part.end + 1], call, in_impl) {
                self.lost = before;
                return false;
            }
        }
        for part in &gone {
            self.cut(part.first, part.end);
        }
        true
    }

    /// Lose all that a macro's call can write. False if we can't tell what that is.
    fn lose_written(&mut self, call: &Item, in_impl: bool) -> bool {
        let items = self.items;
        let Some(bang) = (call.at + 1..call.end).find(|&i| items[i].is("!")).filter(|bang| bang + 1 < call.end) else { return false };
        if self.lose_parts(call, bang, in_impl) {
            return true;
        }
        let given = &items[bang + 2..closing(items, bang + 1).min(call.end)];
        if self.lose_made(&before_in_path(items, bang - 1), word(&items[bang - 1]), given, call, in_impl) {
            self.cut(call.first, call.end);
            return true;
        }
        let name = word(&items[bang - 1]);
        if self.is_theirs_too(name) && !self.is_sure(name, if self.within == 0 { call.at } else { self.call }) {
            return false;
        }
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
                let is_for = |at: &usize| items[*at].is("for") && !is(items, at + 1, "<");
                // Or the trait gets a type of this crate that is surely gone. Then no value that stays could have chosen the impl.
                header.clone().find(is_for).is_some_and(|of| self.loses(of + 1, bounds) || (i + 1..of).any(|at| items[at].is_word() && self.loses_type(at)))
            })
        })
    }

    /// Whether a value of the type at this token never turns into another type by itself, as a reference or a `Box` can.
    fn stays_itself(&self, at: usize) -> bool {
        // A `&str` or a `&[T]` is as far as a reference can turn. A `&mut` can still become a `&`.
        if self.items[at].is("&") {
            let to = at + 1 + usize::from(self.items.get(at + 1).is_some_and(|t| t.text.starts_with('\'')));
            let is_array = || (to..closing(self.items, to)).any(|i| self.items[i].is(";")); // a `&[T; 4]` becomes a `&[T]`
            return self.items.get(to).is_some_and(|t| t.is("str") || t.is("[") && !is_array());
        }
        let name = &self.items[at].text;
        let defines = |items: &[Token]| (1..items.len()).any(|i| items[i].text == *name && items[i - 1].is_in(&["struct", "enum"]));
        self.items[at].is_in(&["[", "str", "String", "Vec"]) || self.read.iter().any(|(_, items)| defines(items))
    }

    /// Whether Rattle refuses a place from the token `start` up to `end`.
    fn refuses(&self, start: usize, end: usize) -> bool {
        if self.within > 0 {
            return true;
        }
        let within = self.items[start].start..self.items.get(end).map_or(usize::MAX, |t| t.start);
        self.refused.iter().any(|(file, at)| file == self.file && within.contains(at))
    }

    /// Whether all that Rattle refuses in the head of this method is that it overrides a ready-made one.
    fn is_override(&self, item: &Item, end: usize) -> bool {
        let within = self.items[item.first].start..self.items.get(end).map_or(usize::MAX, |t| t.start);
        let mut here = self.refused.iter().filter(|(file, at)| file == self.file && within.contains(at)).peekable();
        self.within == 0 && here.peek().is_some() && here.all(|place| self.lost.overrides.contains(place))
    }

    /// Whether another crate could see this item, as far as its own words say.
    fn is_public(&self, item: &Item) -> bool {
        (item.start..item.at).any(|i| self.items[i].is("pub") && !is(self.items, i + 1, "(") || self.items[i].is("$"))
    }

    /// Lose an item's own name, and cut it.
    fn lose(&mut self, item: &Item, owner: Option<&str>) -> Result<(), Stop> {
        let Some(name) = item.name else { return self.stop(item, "Rox can't tell the name of an item here") };
        let name = word(&self.items[name]).to_string();
        if item.kind == "trait" {
            // A call that stayed could find another method of the same name.
            let methods = members(self.items, item);
            if self.is_public(item) {
                self.lost.traits.entry(name.clone()).or_default().extend(methods);
            } else {
                self.lost.inside.methods.extend(methods);
            }
        }
        match (&self.of, owner) {
            (Some(of), Some("type")) => {
                let to = if self.is_public(item) { &mut self.lost.own_methods } else { &mut self.lost.inside.own_methods };
                to.insert((of.clone(), name));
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
                    if self.hidden && !(item.start..item.at).any(|i| items[i].is("pub")) {
                        continue;
                    }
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
                    // What Rattle refuses in it is in all that it writes.
                    if let Some(name) = item.name.filter(|_| self.refuses(item.at, item.end + 1) || self.loses(item.at, item.end + 1)) {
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
                    if self.within > 0 {
                        let hidden = std::mem::replace(&mut self.hidden, true);
                        if let Some(block) = item.block {
                            self.all(split(items, block + 1, item.end), None)?;
                        }
                        self.hidden = hidden;
                        self.lose(item, None)?;
                        continue;
                    }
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
                    let rewrites = item.attributes.iter().any(|&(at, end)| self.is_only_for_the_body(at, end));
                    let hides_type = header.clone().find(|&i| items[i].is("->")).is_some_and(|i| items[i..header.end].iter().any(|t| t.is("impl")));
                    if gone || self.loses(header.start, header.end) || hides_type && (rewrites || self.loses(header.end, item.end)) {
                        if owner == Some("trait") {
                            let Some(name) = item.name.filter(|_| self.is_override(item, own_end) && !self.loses(header.start, header.end)) else {
                                return Ok(true);
                            };
                            // A call by its name would now mean the ready-made one.
                            self.lost.methods.insert(word(&items[name]).to_string());
                            self.cut(item.first, item.end);
                            continue;
                        }

                        self.lose(item, owner)?;
                    } else if let (Some(block), Some(name)) = (item.block, item.name)
                        && (rewrites || self.loses(block, item.end))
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
        let (mut trait_path, mut surely_gone) = (None, false);
        if let Some(split_at) = split_at {
            let (mut depth, mut path) = (0, vec![]);
            for (i, token) in items.iter().enumerate().take(split_at).skip(parameters + 1) {
                depth += turn(i);
                if token.is_word() && depth == 0 {
                    path.push(word(token));
                }
            }
            // If its type or what the trait gets goes too, nothing that stays could have used this impl.
            surely_gone = (parameters + 1..bounds).any(|i| self.loses_type(i));
            let matters = self.settled && !surely_gone;
            let of_generic: BTreeSet<&str> = generic.iter().copied().collect();
            let gets = (parameters + 1..split_at).find(|&i| items[i].is("<")).map_or(split_at, |i| i + 1);
            let names = [(of, bounds), (gets, split_at)].map(|(start, end)| self.lost.given.type_at(items, start, end, &of_generic));
            if self.loses_path(&path)
                || (!self.refuses(item.first, item.end + 1) || self.within > 0 && self.loses(item.at, block))
                    && path.last().is_some_and(|last| BY_ARGUMENT.contains(last))
            {
                // A bare `5` could turn into what another `From` takes, in ways that don't name `From`. Then the type goes, as below.
                let is_number =
                    matters && !self.loses_path(&path) && (self.could_be_bare(parameters + 1, split_at) || self.hides_bare(parameters + 1, split_at));
                if matters && !self.loses_path(&path) {
                    // `TryFrom` comes with `From`, and not the other way around.
                    let from = usize::from(path.last() == Some(&"TryFrom"));
                    let [this, gets] = names.clone();
                    for (by, into) in &[("From", "Into"), ("TryFrom", "TryInto")][from..] {
                        self.lost.gone.insert((by.to_string(), this.clone(), gets.clone()));
                        self.lost.gone.insert((into.to_string(), gets.clone(), this.clone()));
                    }
                    // `X::from(5)` could take another one.
                    let end = (of..bounds).find(|&i| items[i].is("<")).unwrap_or(bounds);
                    for by in &["from", "try_from"][from..] {
                        self.lost.own_methods.insert((word(&items[end - 1]).to_string(), by.to_string()));
                    }
                }
                if !is_number {
                    return Ok(());
                }
            }
            let is_std = |(name, _): &&(&str, &[&str])| path.last() == Some(name) && !self.own.contains_key(*name);
            let stays = |name: &str| (parameters + 1..split_at).any(|i| items[i].is(name) && is(items, i + 1, "<") && self.stays_itself(i + 2));
            let operates = OPERATORS.iter().find(is_std).filter(|(name, _)| stays(name));
            if let Some((_, methods)) = operates.or(BY_METHOD.iter().find(is_std))
                && !self.could_be_bare(item.at, block)
                && (!self.hides_bare(parameters + 1, split_at) || self.loses(of, bounds))
            {
                self.lost.gone.extend(path.last().filter(|_| matters).map(|name| (name.to_string(), names[0].clone(), names[1].clone())));
                // `Type::default()` names the type, unless it is something like `<&Type>::default()`.
                let end = (of..bounds).find(|&i| items[i].is("<")).unwrap_or(bounds);
                // Only a value of its type could have called one, so it no longer counts once that type is gone.
                if !matters {
                    return Ok(());
                }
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
            if ["Index", "IndexMut"].iter().any(|name| path.last() == Some(name) && !self.own.contains_key(*name))
                && (self.is_index_by_range(parameters + 1, split_at, bounds, &of_generic) || self.is_index_of_target(of, bounds, block, &of_generic))
            {
                self.lost.gone.extend(path.last().filter(|_| matters).map(|name| (name.to_string(), names[0].clone(), names[1].clone())));
                return Ok(());
            }
            if let Some(name) = self.own_trait(&path).filter(|name| self.own.contains_key(*name)) {
                let of = &items[of..bounds];
                // Nothing there can have such a value.
                if matches!(of, [a, b, name, c] if a.is("Box") && b.is("<") && c.is(">") && name.is_in(&UNBOXED) && self.is_only_of_std(word(name))) {
                    return Ok(());
                }
                // A call on such a value then has no meaning, unless it finds another method of that name. See `needing`.
                let has_arguments = (parameters + 1..split_at).any(|i| items[i].is("<") && !(i + 1..split_at).all(|i| !items[i].is_word() || items[i].is("_")));
                if let [only] = of
                    && NO_SIZE.contains(&word(only))
                    && self.is_only_of_std(word(only))
                    && !has_arguments
                {
                    self.lost.gone.extend(matters.then(|| (name.to_string(), word(only).to_string(), "*".to_string())));
                    return Ok(());
                }
            }
            if ["Display", "Debug"].iter().any(|name| path.last() == Some(name) && !self.own.contains_key(*name)) && self.shows_a_dyn(of, block) {
                self.lost.gone.extend(matters.then(|| (path[path.len() - 1].to_string(), DYN.to_string(), "*".to_string())));
                return Ok(());
            }
            // Nothing here can have a value of such a type, so nothing here could have used this impl. Another crate could.
            if (self.is_never_made(of, bounds) || self.is_bridge_for_others(item, of, bounds, &generic))
                && let Some(name) = self.own_trait(&path)
            {
                self.lost.for_others.insert(name.to_string());
                return Ok(());
            }
            // A trait without methods can't change what a call means. All that needs this impl has no meaning without it.
            if let Some(name) = self.own_trait(&path)
                && self.own.contains_key(name)
                && !self.paths.can_do.contains(name)
                && !self.paths.bounds.contains(name)
                && !self.could_be_bare(item.at, block)
            {
                if matters && self.hides_bare(parameters + 1, bounds) {
                    // `tag(5)` with `T: Mark` could take another type.
                    let name = name.to_string();
                    self.lost.traits.insert(name.clone(), self.own[&name].clone());
                    self.lost.names.insert(name);
                    return Ok(());
                }
                self.lost.for_others.insert(name.to_string());
                self.lost.gone.extend(matters.then(|| (name.to_string(), names[0].clone(), names[1].clone())));
                return Ok(());
            }
            trait_path = Some(path);
        }
        // A type of this crate that is surely gone was in what the trait gets: no value that stays could have chosen this impl.
        if !self.settled || surely_gone {
            return Ok(());
        }
        // Without this impl, a call on its type could mean something else. So all that names the type goes too.
        if !self.loses(of, bounds) {
            let own = trait_path.as_deref().and_then(|path| self.own.get_key_value(self.own_trait(path)?));
            // The type can go by another name here, and the impl is then of what stays under its own.
            let is_alias = (of..bounds.max(of)).any(|i| items[i].is_word() && self.heard.types.aliases.contains(word(&items[i])));
            if let Some(by) = trait_path.as_deref().and_then(|path| path.last()).filter(|_| is_alias) {
                let pairs = [("From", "Into"), ("TryFrom", "TryInto")];
                let also = pairs.iter().filter(|(from, _)| from == by).map(|(_, into)| *into);
                self.lost.gone.extend([*by].into_iter().chain(also).map(|by| (by.to_string(), "*".to_string(), "*".to_string())));
                if let Some((name, methods)) = own {
                    self.lost.names.insert(name.clone());
                    self.lost.traits.insert(name.clone(), methods.clone());
                }
            }
            let types = items[of..bounds.max(of)].iter().filter(|t| t.is_word() && self.names_type(word(t)) && !t.is_in(&generic));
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

    /// Whether an `Index` for all values of a type of this file only indexes what the value derefs to. Without it, `v[i]` goes on there by itself.
    fn is_index_of_target(&self, of: usize, bounds: usize, block: usize, generic: &BTreeSet<&str>) -> bool {
        let items = self.items;
        let is_open = items[of + 1..bounds].iter().all(|t| t.is_in(&["<", ">", ","]) || t.text.starts_with('\'') || generic.contains(word(t)));
        let inside: Vec<Item> = split(items, block + 1, closing(items, block)).into_iter().filter(|item| item.kind != "type").collect();
        let [only] = &inside[..] else { return false };
        let Some(body) = only.block.filter(|_| only.kind == "fn") else { return false };
        let texts: Vec<&str> = items[body + 1..closing(items, body)].iter().map(|t| t.text.as_str()).collect();
        let is_shared = matches!(texts[..], ["&", "(", "*", "*", "self", ")", "[", _, "]"]);
        let is_mut =
            matches!(texts[..], ["&", "mut", "(", "*", "*", "self", ")", "[", _, "]"] | ["&", "mut", "(", "&", "mut", "*", "*", "self", ")", "[", _, "]"]);
        // The index is the one that it was given, as it is.
        let by = items[texts.len() + body - 1].text.as_str();
        let is_given = items[only.at..body].windows(2).filter(|w| w[0].is(by) && w[1].is(":")).count() == 1;
        let name = word(&items[of]);
        let is_own = || self.heard.types_in.get(self.file).is_some_and(|here| here.is_sure(name)) || self.is_own_type(name);
        is_open && (is_shared || is_mut) && is_given && is_own()
    }

    /// Whether this is an `Index` by a range, for all values of a type of this file that doesn't hand on an index to another type.
    /// Without it, `a[2..5]` has no meaning. An impl for some of the values, such as `Many<u8>`, could have settled which type a value has.
    fn is_index_by_range(&self, start: usize, split_at: usize, bounds: usize, generic: &BTreeSet<&str>) -> bool {
        let items = self.items;
        let Some(open) = (start..split_at).find(|&i| items[i].is("<")) else { return false };
        let is_range = |t: &Token| t.is_in(&RANGES) && !self.heard.types.made.contains_key(&t.text) || t.is_in(&["<", ">", "(", ")"]);
        let name = word(&items[split_at + 1]);
        let is_open = items[split_at + 2..bounds].iter().all(|t| t.is_in(&["<", ">", ","]) || t.text.starts_with('\'') || generic.contains(word(t)));
        let is_deref = |items: &[Token]| items.windows(3).any(|w| w[0].is_in(&["Deref", "DerefMut"]) && w[1].is("for") && w[2].is(name));
        // `Deref for $name` could be for this type as well.
        let is_unclear = |items: &[Token]| items.windows(3).any(|w| w[0].is_in(&["Deref", "DerefMut"]) && w[1].is("for") && !w[2].is_word());
        // `usize` alone is no range.
        let has_range = || items[open + 1..split_at].iter().any(|t| t.text.starts_with("Range") || t.is("Bound"));
        let is_own = || self.heard.types_in.get(self.file).is_some_and(|here| here.is_sure(name)) || self.is_own_type(name);
        let hands_on = || self.read.iter().any(|(_, items)| is_deref(items) || is_unclear(items));
        items[open + 1..split_at].iter().all(is_range) && has_range() && is_open && is_own() && !hands_on()
    }

    /// Whether this name in an impl's type is one of a type, and no built-in one. Most start with a capital.
    /// Another, such as `i256`, has to be defined or imported here: without that, `f16` is the built-in one.
    fn names_type(&self, name: &str) -> bool {
        let is_brought = || self.heard.uses.iter().any(|(file, uses)| *file == self.file && uses.contains_key(name));
        is_upper(name) || self.is_from_here(name) || is_brought() && self.is_own_type(name)
    }

    /// Whether this name means a type of this crate here, whatever other crates have.
    fn is_own_type(&self, name: &str) -> bool {
        let types = &self.heard.types;
        match self.imported(name) {
            None => types.is_sure(name),
            Some((from, source)) => self.paths.is_own(from) && source == name && types.made.contains_key(name) && !types.other.contains(name),
        }
    }

    /// Whether an impl is a bridge from a lost trait of another crate, and nothing here can have a value of a type that has that trait.
    fn is_bridge_for_others(&self, item: &Item, of: usize, bounds: usize, generic: &[&str]) -> bool {
        let (items, block) = (self.items, item.end);
        let head = (of..block).find(|&i| items[i].is("{")).unwrap_or(block);
        if self.within > 0 || bounds != of + 1 || !generic.contains(&items[of].text.as_str()) {
            return false;
        }
        let Some((path, last)) = bridge::bound(items, item.at, head, &items[of].text) else { return false };
        let [library, .., name] = path[..] else { return false };
        if !self.loses_path_to(last) || ["std", "core", "alloc"].contains(&library) || self.paths.is_own(library) {
            return false;
        }
        // The impl alone names the library.
        let names_it = |(file, items): &(&str, Vec<Token>)| {
            let is_in_it = |i: usize| *file == self.file && (item.first..=item.end).contains(&i);
            (0..items.len()).any(|i| items[i].is(library) && !is_in_it(i))
        };
        if self.read.iter().any(names_it) {
            return false;
        }
        let sources = |library: &str| get(self.missing, library).cloned().unwrap_or_else(|| (self.rules.others)(library));
        let is_said = |word: &str| self.read.iter().any(|(_, items)| items.iter().any(|t| t.is(word)));
        let others: BTreeSet<&str> = self.missing.iter().map(|(name, _)| name.as_str()).chain(self.lost.outside.keys().map(String::as_str)).collect();
        others.iter().filter(|other| **other != library).all(|other| sources(other).iter().all(|(_, text)| bridge::names_neither(text, library, name)))
            && bridge::keeps_to_itself(&sources(library), library, name, &is_said)
    }

    /// Whether nothing but `std` can be behind this name of a type here.
    fn is_only_of_std(&self, name: &str) -> bool {
        let from: Vec<_> = self.heard.uses.iter().filter_map(|(_, uses)| uses.get(name)).collect();
        let is_fine = |(from, source): &(&str, &str)| *source == name && ["std", "core", "alloc", "self", "crate", "super"].contains(from);
        let types = &self.heard.types;
        !types.made.contains_key(name) && !types.aliases.contains(name) && !from.is_empty() && from.into_iter().all(is_fine)
    }

    /// Whether this is `dyn Own` with a body that only calls the method of the same name of that trait, as in `Own::fmt(self, f)`.
    /// Without the impl, a call goes on to that one, and `{}` has no meaning.
    fn shows_a_dyn(&self, of: usize, block: usize) -> bool {
        let items = self.items;
        let Some(name) = items.get(of + 1).filter(|t| items[of].is("dyn") && t.is_word()).map(word) else { return false };
        let is_plain = items[of + 2..block].iter().all(|t| t.is("+") || t.text.starts_with('\'') || t.is("_"));
        let inside = split(items, block + 1, closing(items, block));
        let [only] = &inside[..] else { return false };
        let Some(body) = only.block.filter(|_| only.kind == "fn" && is(items, only.at + 1, "fmt")) else { return false };
        let writes = &items[body + 1..closing(items, body)];
        let calls = matches!(writes, [a, b, c, d, me, e, f, g] if a.is(name) && b.is("::") && c.is("fmt") && d.is("(") && me.is("self") && e.is(",") && f.is_word() && g.is(")"));
        is_plain && calls && self.own.get(name).is_some_and(|methods| methods.contains("fmt"))
    }

    /// Whether the type of an impl is one that only `std` makes, by a method that this crate never names, and the impl alone names it.
    fn is_never_made(&self, of: usize, end: usize) -> bool {
        let path: Vec<&str> = self.items[of..end].iter().take_while(|t| t.is_word() || t.is("::")).filter(|t| t.is_word()).map(word).collect();
        let said = |word: &str| self.heard.said.get(word).copied().unwrap_or(0);
        let is_std = match path[..] {
            [module, _] => module == "fmt" && self.imported("fmt").is_some_and(|(from, name)| ["std", "core", "alloc"].contains(&from) && name == "fmt"),
            ["std" | "core" | "alloc", "fmt", _] => true,
            _ => false,
        };
        // All ways to such a value count, since one of the two types can stand for the other.
        is_std && FROM_ONE_CALL.iter().any(|(name, _)| path.last() == Some(name)) && FROM_ONE_CALL.iter().all(|(name, call)| said(call) == 0 && said(name) <= 1)
    }

    /// Where a `use` gets this name from: the first word of its path, and the name that it has there.
    fn imported(&self, name: &str) -> Option<(&'a str, &'a str)> {
        // This file's own import comes first.
        let of = |is_here: bool| self.heard.uses.iter().filter(move |(file, _)| (*file == self.file) == is_here).find_map(|(_, uses)| uses.get(name));
        of(true).or_else(|| of(false)).copied()
    }

    /// Whether an attribute leaves all but the body of its function as it is.
    fn is_only_for_the_body(&self, at: usize, end: usize) -> bool {
        let path: Vec<&str> = self.items[at + 2..end].iter().take_while(|t| t.is_word() || t.is("::")).filter(|t| t.is_word()).map(word).collect();
        ONLY_THE_BODY.iter().any(|(name, from)| match path[..] {
            [one] => one == *name && self.imported(name) == Some((from, name)),
            [first, .., last] => first == *from && last == *name,
            [] => false,
        })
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
                _ if item.kind == "fn" && item.block.is_some() && self.is_only_for_the_body(at, end) => self.cut(at, end),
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

    /// The methods that go with a refused import from `std`, which are none for what isn't a trait. None at all if Rox can't tell them.
    fn lacks(&self, words: &[&str]) -> Option<&'static [&'static str]> {
        // `extern crate std;` and then `use self::std::..`.
        let words = if words.first() == Some(&"self") && !self.is_own_module("std", &[]) { &words[1..] } else { words };
        let words = &words[..words.iter().position(|w| *w == "as").unwrap_or(words.len())];
        let [head, second, ..] = words else { return None };
        let source = words.last()?;
        if !STD.contains(head) || *source == "self" {
            return None;
        }
        let known = if *second == "os" { &OS_TRAITS[..] } else { &LACKING[..] }.iter().find(|(name, _)| name == source).map(|(_, methods)| *methods);
        known.or_else(|| (!STD_TRAITS.contains(source) && !source.ends_with("Ext")).then_some(&[]))
    }

    /// Whether this is a `use other as name` that Rattle refuses, as it does for a crate. A crate, module or function has no methods to lose with
    /// it, so the name can just go.
    fn is_refused_alias(&self, is_refused: bool, words: &[&str]) -> bool {
        let is_plain = |name: &&str| !is_upper(name) && !["crate", "self", "super"].contains(name);
        is_refused && matches!(words, [from] | [from, "as", _] if is_plain(from))
    }

    fn a_use(&mut self, item: &Item) -> Result<(), Stop> {
        let items = self.items;
        let parts = parts(items, item.at + 1, item.end);
        // It can also refuse a word before the braces, and then all that is in them.
        let mut refused: Vec<bool> = parts.iter().map(|part| self.within == 0 && self.refuses(part.start, part.end)).collect();
        if self.within == 0 && !refused.contains(&true) && self.refuses(item.at, item.end) {
            refused.fill(true);
        }
        let mut going = vec![];
        for (part, is_refused) in parts.iter().zip(refused) {
            let words: Vec<&str> = part.path.iter().filter(|t| t.is_word()).map(|t| word(t)).collect();
            let whole: Vec<&str> = words.iter().copied().chain((part.name == "*").then_some("*")).collect();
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
            } else if (is_refused || self.within > 0)
                && matches!(words[..], ["std" | "core" | "alloc", module, name, ..] if NO_TRAITS.contains(&module) && !YET_TRAITS.contains(&name) && name != "self")
                && (part.name != "*" || words[1] == "arch")
            {
                // Rattle's `std` doesn't have it.
                if part.name == "*" {
                    let names = items.iter().filter(|t| t.is_word() && PROCESSOR.iter().any(|start| t.text.starts_with(start)));
                    self.lose_import(item, &names.map(|t| word(t).to_string()).collect::<Vec<_>>(), &BTreeSet::new());
                }
            } else if let Some(methods) = self.lacks(&words).filter(|_| is_refused && part.name != "*") {
                self.lose_import(item, &[], &methods.iter().map(|m| m.to_string()).collect());
            } else if self.within > 0 {
                if part.name == "*" {
                    return self.stop(item, "a macro here brings in any name");
                }
            } else if words.is_empty()
                || !self.is_refused_alias(is_refused, &words) && !self.loses_path(&whole) && !words.iter().any(|name| self.lost.macros.contains(*name))
            {
                continue;
            }
            // The module stays, and the name is still lost for whatever else it meant.
            if !(part.name != "*" && self.brings_module(&whole)) {
                going.push((part.start, part.end));
            }
            if part.name == "*" && (item.start..item.at).any(|i| items[i].is("pub")) {
                // Here, Rattle says which of them something needs. Another crate has to know.
                let from = words.last().map(|last| self.paths.all_of(last, self.read)).unwrap_or_default();
                self.lost.for_others.extend(from);
            }
            if !["_", "*", "self"].contains(&part.name) {
                self.lose_import(item, &[part.name.to_string()], &BTreeSet::new());
            }
        }
        if going.len() == parts.len() && !parts.is_empty() {
            self.cut(item.first, item.end);
        } else {
            for (start, end) in emptied(items, item.at + 1, item.end, &going) {
                self.cut(start, if is(items, end, ",") { end } else { end - 1 });
            }
        }
        Ok(())
    }
}
