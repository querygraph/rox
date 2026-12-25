//! Calls that go through a pointer to another method in Rattle than in `rustc`.
//!
//! `impl<T: ?Sized + Own> Own for Box<T>` is also for a `Box<str>`. In Rattle no parameter can be a `str`, a slice or a `dyn`, so that impl
//! isn't for one there, and `b.own()` goes on to the `own` of `str` without a word. That means the same if the impl only hands on to the inner
//! value. If it does anything else, we set aside each call of a method of that name, on whatever value.
//!
//! An impl for each `T: ?Sized` is alike: there `s.more()` has `&str` for `T`, and not `str`. So it matters what tells the two apart, such as
//! a constant of theirs, or their size.
use crate::needing::Calls;
use crate::source::{Token, between_commas, body_or_end, closing, is_import, says};
use std::collections::{BTreeMap, BTreeSet};

/// What can tell a pointer from what it leads to.
const TELLS_APART: [&str; 12] =
    ["ToOwned", "Owned", "to_owned", "size_of", "size_of_val", "align_of", "align_of_val", "type_name", "type_name_of_val", "type_id", "TypeId", "Pointee"];

const PINNED: &[&str] = &["Pin", "::", "new", "(", "&", "mut", "*", "*", "self", ")"];

/// Types of `std` around a value that no call goes on to. Without an impl, a call on one has no meaning.
const CLOSED: [&str; 7] = ["Cell", "Mutex", "PhantomData", "RefCell", "RwLock", "UnsafeCell", "Weak"];

/// A function, constant or type of a trait or an impl.
struct Member<'a> {
    items: &'a [Token],
    kind: &'a str,
    name: &'a str,
    at: usize,
    /// Its braces, its `=`, or its `;`.
    body: usize,
    end: usize,
}

/// Each macro with one rule that takes nothing and writes no other macro's items, and the place of its body.
type Macros<'a> = BTreeMap<&'a str, (&'a [Token], usize)>;

fn macros<'a>(files: &[&'a [Token]]) -> Macros<'a> {
    let mut found = Macros::new();
    let mut all = BTreeSet::new();
    for items in files {
        for i in (0..items.len()).filter(|&i| says(items, i, &["macro_rules", "!"]) && i + 7 < items.len()) {
            let (name, end) = (word(&items[i + 2]), closing(items, i + 3));
            let body = i + 7;
            let is_plain = says(items, i + 4, &["(", ")", "=>"]) && items[body].is("{") && (closing(items, body) + 1..end).all(|j| items[j].is(";"));
            let is_whole = is_plain && !items[body..closing(items, body)].iter().any(|t| t.is_in(&["!", "$"]));
            // Two of one name could be for two systems.
            if all.insert(name) && is_whole {
                found.insert(name, (*items, body));
            } else {
                found.remove(name);
            }
        }
    }
    found
}

/// A trait or an impl of one.
struct Block<'a> {
    items: &'a [Token],
    at: usize,
    block: usize,
    members: Vec<Member<'a>>,
    /// Whether a macro can write more members here.
    is_open: bool,
}

fn word(token: &Token) -> &str {
    token.text.strip_prefix("r#").unwrap_or(&token.text)
}

fn texts(items: &[Token]) -> Vec<&str> {
    items.iter().map(word).collect()
}

fn read<'a>(items: &'a [Token], at: usize, macros: &Macros<'a>) -> Option<Block<'a>> {
    let block = body_or_end(items, at).filter(|&b| items[b].is("{"))?;
    let (members, is_open) = members(items, block, macros);
    Some(Block { items, at, block, members, is_open })
}

/// The members in the braces at `block`, and whether there can be more. A macro that is given nothing always writes the same ones.
fn members<'a>(items: &'a [Token], block: usize, macros: &Macros<'a>) -> (Vec<Member<'a>>, bool) {
    let (mut members, mut is_open, mut i, end) = (vec![], false, block + 1, closing(items, block));
    while i < end {
        let is_member =
            items[i].is_in(&["fn", "type"]) || items[i].is("const") && !items.get(i + 1).is_some_and(|t| t.is_in(&["fn", "unsafe", "async", "extern"]));
        if is_member && i + 1 < end {
            let kind = items[i].text.as_str();
            let (body, last) = if kind == "fn" {
                let body = body_or_end(items, i).unwrap_or(end).min(end);
                (body, if items[body].is("{") { closing(items, body) } else { body })
            } else {
                let last = (i..end).find(|&j| items[j].is(";")).unwrap_or(end);
                ((i..last).find(|&j| items[j].is("=")).unwrap_or(last), last)
            };
            is_open |= items[i + 1].is("$");
            members.push(Member { items, kind, name: word(&items[i + 1]), at: i, body, end: last });
            i = last + 1;
        } else if let Some((items, body)) = macros.get(word(&items[i])).filter(|_| says(items, i + 1, &["!", "(", ")"])) {
            let (made, _) = self::members(items, *body, &Macros::new());
            members.extend(made);
            i += 4;
        } else {
            is_open |= items[i].is_in(&["!", "$"]);
            i = if items[i].is_in(&["(", "[", "{"]) { closing(items, i) } else { i } + 1;
        }
    }
    (members, is_open)
}

/// Whether a function only calls the same one of the inner value, with the same arguments.
fn hands_on(of: &Block, member: &Member, by: &str, is_ref: bool) -> bool {
    let items = member.items;
    let Some(start) = (member.at..member.body).find(|&i| items[i].is("(")) else { return false };
    let given = between_commas(items, start + 1, closing(items, start));
    let Some((own, others)) = given.split_first() else { return false };
    if !items[own.0..own.1].iter().any(|t| t.is("self")) {
        return false;
    }
    let mut arguments = vec![];
    for &(from, to) in others {
        if !items[from].is_word() || !says(&items[..to], from + 1, &[":"]) {
            return false;
        }
        arguments.extend([",", word(&items[from])]);
    }
    let mut writes = texts(&items[member.body + 1..closing(items, member.body)]);
    // `(**self).log(record);`, in a function that gives nothing.
    if writes.last() == Some(&";") && !items[member.at..member.body].iter().any(|t| t.is("->")) {
        writes.pop();
    }
    // `T::m(self)` and `<T as Own>::m(self)`, or `Own::m(&**self)`.
    let tails: [&[&str]; 7] = [
        &["self"],
        &["*", "self"],
        &["&", "*", "*", "self"],
        &["&", "mut", "*", "*", "self"],
        &["&", "mut", "*", "self"],
        PINNED,
        &["Pin", "::", "new", "(", "&", "mut", "*", "*", "*", "self", ")"],
    ];
    let name = member.name;
    let tail = |by_type: bool| {
        tails.iter().enumerate().any(|(i, tail)| {
            let is_right = match i {
                0 => by_type,
                1 | 4 => by_type || is_ref,
                _ => true,
            };
            is_right && writes.ends_with(&[&[name, "("], *tail, &arguments, &[")"]].concat()) && {
                let before = &writes[..writes.len() - tail.len() - arguments.len() - 3];
                match before {
                    [each, "::"] if by_type => generic(of).contains(each),
                    ["<", each, "as", .., ">", "::"] if by_type => generic(of).contains(each) && before.iter().filter(|t| **t == "::").count() <= 2,
                    [path @ .., each, "::"] if !by_type => *each == by && path.iter().all(|t| *t == "::" || t.chars().all(|c| c.is_alphanumeric() || c == '_')),
                    _ => false,
                }
            }
        })
    };
    let starts: [&[&str]; 13] = [
        &["(", "*", "*", "self", ")"],
        &["(", "*", "self", ")"],
        &["self", ".", "as_ref", "(", ")"],
        &["self", ".", "as_mut", "(", ")"],
        &["self", ".", "deref", "(", ")"],
        &["self", ".", "deref_mut", "(", ")"],
        &["(", "&", "*", "*", "self", ")"],
        &["(", "&", "mut", "*", "*", "self", ")"],
        PINNED,
        &["Pin", "::", "new", "(", "&", "*", "*", "self", ")"],
        &["Pin", "::", "new", "(", "&", "mut", "*", "*", "self", ".", "get_mut", "(", ")", ")"],
        &["self", ".", "get_mut", "(", ")", ".", "as_mut", "(", ")"],
        &["self", ".", "as_deref_mut", "(", ")"],
    ];
    let by_dot = starts
        .iter()
        .enumerate()
        .any(|(i, start)| (i != 1 || is_ref) && [*start, &[".", name, "("], arguments.get(1..).unwrap_or(&[]), &[")"]].concat() == writes);
    by_dot || tail(true) || tail(false)
}

/// The first of the parameters, each a name.
fn generic<'a>(of: &Block<'a>) -> BTreeSet<&'a str> {
    let items = of.items;
    let (mut depth, mut found) = (0, BTreeSet::new());
    for i in of.at + 1..of.block {
        if depth == 1 && items[i].is_word() && items[i - 1].is_in(&["<", ","]) {
            found.insert(word(&items[i]));
        }
        depth += i32::from(items[i].is("<")) - i32::from(items[i].is(">"));
        if depth == 0 {
            break;
        }
    }
    found
}

/// Where the type of an impl begins, and what ends it.
fn split(of: &Block) -> Option<(usize, usize)> {
    let items = of.items;
    let mut depth = 0;
    let mut at = None;
    for i in of.at + 1..of.block {
        depth += i32::from(items[i].is("<")) - i32::from(items[i].is(">"));
        if depth == 0 && at.is_none() && items[i].is("for") && !items[i + 1].is("<") {
            at = Some(i + 1);
        } else if depth == 0 && items[i].is("where") {
            return Some((at?, i));
        }
    }
    Some((at?, of.block))
}

/// The names of the methods whose call could reach another one in Rattle, in a crate with these files and in those that use it.
pub fn unlike(files: &[&[Token]]) -> BTreeSet<String> {
    if !files.iter().any(|items| items.iter().any(|t| t.is_in(&["Sized", "Cow"]))) {
        return BTreeSet::new();
    }
    let macros = macros(files);
    let (mut traits, mut impls, mut types): (BTreeMap<&str, Vec<Block>>, Vec<Block>, BTreeSet<&str>) = Default::default();
    // Whether each impl is in a macro.
    let mut within: Vec<bool> = vec![];
    for items in files {
        let mut inside = 0;
        for i in 0..items.len().saturating_sub(1) {
            if says(items, i, &["macro_rules", "!"]) && i + 3 < items.len() {
                inside = closing(items, i + 3);
            }
            if items[i].is("trait") && items[i + 1].is_word() {
                read(items, i, &macros).into_iter().for_each(|block| traits.entry(word(&items[i + 1])).or_default().push(block));
            } else if items[i].is_in(&["struct", "enum", "union"]) && items[i + 1].is_word() {
                types.insert(word(&items[i + 1]));
            } else if items[i].is("impl") {
                // `x: impl Own` has no braces of its own, but a function around it can.
                let starts = i == 0 || items[i - 1].is_in(&[";", "{", "}", "]", ")", "unsafe", "default", ">", "*", "+"]);
                if let Some(block) = read(items, i, &macros).filter(|_| starts) {
                    impls.push(block);
                    within.push(i < inside);
                }
            }
        }
    }
    // `use Own as Other` gives a trait another name.
    let mut other_names: BTreeMap<&str, &str> = BTreeMap::new();
    for items in files {
        for i in (1..items.len().saturating_sub(1)).filter(|&i| items[i].is("as") && items[i + 1].is_word()) {
            let is_in_use = (0..i).rev().take_while(|&j| !items[j].is(";")).any(|j| is_import(items, j));
            if is_in_use {
                other_names.insert(word(&items[i + 1]), word(&items[i - 1]));
            }
        }
    }
    let own = |name: &'_ str| -> Option<&str> {
        traits.get_key_value(name).map(|(name, _)| *name).or_else(|| other_names.get(name).copied().filter(|name| traits.contains_key(name)))
    };

    let calls = Calls::new(files);
    let mut found: BTreeSet<String> = BTreeSet::new();
    // The traits that say more of a type than what its methods do, if a pointer says something else than what it leads to.
    let mut telling: BTreeSet<&str> = BTreeSet::new();
    loop {
        let before = (found.len(), telling.len());
        for (each, of_macro) in impls.iter().zip(&within) {
            let items = each.items;
            let head = &items[each.at..each.block];
            let is_open = head.iter().any(|t| t.is("$"));
            // What the macro is given can be in the header, or a macro that it calls gives it.
            let given = if *of_macro && is_open { calls.given(items, each.at) } else { BTreeSet::new() };
            // `cow.rs` leaves out the `?Sized` of a `Cow`.
            if !["Sized", "Cow"].iter().any(|name| head.iter().any(|t| t.is(name)) || given.contains(*name)) {
                continue;
            }
            let place = split(each);
            let of: Vec<&str> = match place {
                Some((start, _)) if !is_open => {
                    let mut depth = 0;
                    let name = (each.at + 1..start - 1).rev().find(|&i| {
                        depth += i32::from(items[i].is(">")) - i32::from(items[i].is("<"));
                        depth == 0 && items[i].is_word()
                    });
                    name.and_then(|i| own(word(&items[i]))).into_iter().collect()
                }
                // An impl of a type's own.
                None if !is_open => continue,
                _ => head.iter().map(word).chain(given.iter().map(String::as_str)).filter_map(own).collect(),
            };
            let params = generic(each);
            let (is_for_all, is_ref, is_for_own) = match place {
                Some((start, end)) if !is_open => {
                    let ty = &items[start..end];
                    let name = ty.iter().find(|t| t.is_word() && !t.is("mut"));
                    (ty.len() == 1 && params.contains(word(&ty[0])), ty[0].is("&"), name.is_some_and(|t| types.contains(word(t))))
                }
                _ => (false, false, false),
            };
            let is_closed = || {
                let Some((start, _)) = place.filter(|_| !is_open) else { return false };
                let name = word(&items[start]);
                let from_std = |name: &str| CLOSED.contains(&name) && !types.contains(name) && !traits.contains_key(name);
                items[start + 1].is("<") && (from_std(name) && !other_names.contains_key(name) || other_names.get(name).is_some_and(|name| from_std(name)))
            };
            // No value of `Own<str>` can be there.
            if is_for_own || is_closed() {
                continue;
            }
            for name in of {
                let known = telling.clone();
                let tells = |t: &Token| TELLS_APART.contains(&word(t)) || known.contains(word(t)) && word(t) != name;
                let declared = &traits[name];
                let is_unclear = each.is_open || declared.iter().any(|block| block.is_open);
                let in_header = head.iter().any(tells);
                // What a macro writes is somewhere in the macros of the crate.
                let is_quiet_with_macros = is_for_all
                    && is_unclear
                    && declared.iter().chain([each]).all(|block| !block.items[block.block..closing(block.items, block.block)].iter().any(tells))
                    && !files.iter().any(|items| in_macros(items).any(tells));
                for member in declared.iter().flat_map(|block| &block.members) {
                    let written = each.members.iter().find(|other| other.name == member.name);
                    let is_quiet = |member: &Member| !member.items[member.at..member.end].iter().any(tells);
                    let default = || declared.iter().flat_map(|block| &block.members).filter(|m| m.name == member.name).all(is_quiet);
                    let is_like = if is_for_all {
                        !in_header && if is_unclear { is_quiet_with_macros } else { written.map_or_else(default, is_quiet) }
                    } else if is_unclear {
                        false
                    } else if member.kind == "fn" {
                        match written {
                            Some(m) => hands_on(each, m, name, is_ref),
                            // The ready-made one then does the same for both, if none replaces it.
                            None => default() && !impls.iter().any(|other| !std::ptr::eq(other, each) && replaces(other, name, member.name)),
                        }
                    } else {
                        // `type Out = T::Out;`
                        written.is_some_and(|m| {
                            let says = texts(&m.items[m.body..m.end]);
                            matches!(says[..], ["=", of, "::", other] if params.contains(of) && other == m.name)
                                || matches!(says[..], ["=", "<", of, "as", .., ">", "::", other] if params.contains(of) && other == m.name)
                        })
                    };
                    if is_like {
                        continue;
                    }
                    let takes_self = || {
                        declared.iter().flat_map(|block| &block.members).any(|m| m.name == member.name && m.items[m.at..m.body].iter().any(|t| t.is("self")))
                    };
                    if member.kind == "fn" && (takes_self() || is_unclear) {
                        found.insert(member.name.to_string());
                    }
                    if member.kind != "fn" || !takes_self() {
                        telling.insert(name);
                    }
                }
            }
        }
        if before == (found.len(), telling.len()) {
            return found;
        }
    }
}

/// All that is in the macros of a file.
fn in_macros(items: &[Token]) -> impl Iterator<Item = &Token> {
    let starts = (0..items.len()).filter(|&i| says(items, i, &["macro_rules", "!"]) && i + 3 < items.len());
    starts.flat_map(|i| &items[i + 3..closing(items, i + 3)])
}

/// Whether an impl, perhaps of this trait, has this method.
fn replaces(of: &Block, by: &str, name: &str) -> bool {
    let head = &of.items[of.at..of.block];
    head.iter().any(|t| t.is(by) || t.is("$")) && (of.is_open || of.members.iter().any(|m| m.name == name))
}
