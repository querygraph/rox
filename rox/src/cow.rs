//! `impl<'a, T: ?Sized + ToOwned> Own for Cow<'a, T>`. Rattle's `Cow<'a, T>` has a `&'a T` and a `T`, so there `T` needs `Clone`, and then
//! `T::Owned` is `T` in `rustc` too. No parameter can be a `str` or a slice there, so an impl with `T: Clone` is for the same values.
//! We write such an impl like that. A call on a `Cow<str>` could then go on to the `str`, which `through.rs` looks after.
use crate::source::{Text, Token, closing, says, tokens};

/// What we write for `ToOwned`. The comment says that the author wrote something else.
const CLONE: &str = "Clone/* ToOwned */";

/// Where the parameters of the impl begin that is for the `Cow` at `at`, and where its header ends. In a macro's call, that is the end of the call.
fn header(items: &[Token], at: usize) -> Option<(usize, usize)> {
    let split = (0..at).rev().find(|&i| !items[i].is_in(&["::", "borrow", "std", "alloc"]))?;
    if !items[split].is("for") {
        return None;
    }
    // Back over the trait, to the `<` of the parameters after `impl`, or at the start of what a macro is given.
    let start = (0..split).rev().take_while(|&i| !items[i].is_in(&[";", "{", "}", "("])).filter(|&i| items[i].is("<")).last()?;
    let begins = start == 0 || items[start - 1].is_in(&["impl", "{", "(", "]"]);
    let mut i = split;
    while i < items.len() && !items[i].is_in(&["{", "}", ")", ";"]) {
        i = if items[i].is_in(&["(", "["]) { closing(items, i) } else { i } + 1;
    }
    (begins && i < items.len()).then_some((start, i))
}

/// What to put in the place of some tokens, by the first and the last of them.
fn changes(items: &[Token], at: usize) -> Option<Vec<(usize, usize, String)>> {
    let is_lifetime = |i: usize| items.get(i).is_some_and(|t| t.text.starts_with('\''));
    let name = at + 4;
    if !says(items, at, &["Cow", "<"]) || !is_lifetime(at + 2) || !says(items, at + 3, &[","]) || !items.get(name)?.is_word() || !says(items, name + 1, &[">"])
    {
        return None;
    }
    let of = items[name].text.as_str();
    let (start, end) = header(items, at)?;
    let mut found = vec![];
    // The bounds of the parameter, which stand after it in the list or in the `where`.
    for i in (start + 1..end).filter(|&i| items[i].is(of) && is(items, i + 1, ":") && items[i - 1].is_in(&["<", ",", "where"])) {
        let mut j = i + 2;
        let mut depth = 0;
        while j < end && !(depth == 0 && items[j].is_in(&[",", ">"])) {
            depth += i32::from(items[j].is("<")) - i32::from(items[j].is(">"));
            if depth == 0 && says(items, j, &["?", "Sized"]) {
                // With the `+` after or before it.
                match (is(items, j + 2, "+"), is(items, j - 1, "+")) {
                    (true, _) => found.push((j, j + 2, String::new())),
                    (_, true) => found.push((j - 1, j + 1, String::new())),
                    _ => return None,
                }
            } else if depth == 0 && items[j].is("ToOwned") {
                // `ToOwned<Owned = X>` says more.
                if is(items, j + 1, "<") {
                    return None;
                }
                found.push((j, j, CLONE.to_string()));
            }
            j += 1;
        }
    }
    if !found.iter().any(|(.., new)| new == CLONE) {
        return None;
    }
    let last = if items[end].is("{") { closing(items, end) } else { end };
    let mut i = start;
    while i < last {
        let length = if says(items, i, &["<", of, "as", "ToOwned", ">", "::", "Owned"]) {
            7
        } else if says(items, i, &[of, "::", "Owned"]) && !is(items, i.wrapping_sub(1), "::") {
            3
        } else {
            0
        };
        if length > 0 {
            found.push((i, i + length - 1, of.to_string()));
        }
        i += length.max(1);
    }
    // Any other word about it would be about something that we don't know.
    let is_changed = |i: usize| found.iter().any(|(from, to, _)| (*from..=*to).contains(&i));
    let is_known = (start..last).all(|i| !items[i].is_in(&["ToOwned", "to_owned", "into_owned"]) || is_changed(i));
    found.sort();
    is_known.then_some(found)
}

fn is(items: &[Token], at: usize, text: &str) -> bool {
    items.get(at).is_some_and(|t| t.is(text))
}

/// The same file with each such impl written for `T: Clone`, on the same lines.
pub fn with_clone(whole: &[char]) -> Text {
    let items = tokens(whole);
    let is_one = |i: usize| items.get(i).is_some_and(|t| t.is_in(&["Cow", "ToOwned", "Clone"]));
    // `use .. as Cow;`, but not `<T as ToOwned>`.
    let renames = |i: usize| items[i].is("as") && items.get(i + 2).is_some_and(|t| t.is_in(&[";", ",", "}"]));
    let makes = |i: usize| is_one(i + 1) && (items[i].is_in(&["struct", "enum", "union", "type", "trait"]) || renames(i));
    if !items.iter().any(|t| t.is("ToOwned")) || (0..items.len()).any(makes) {
        return whole.to_vec();
    }
    let mut all: Vec<_> = (0..items.len()).filter_map(|at| changes(&items, at)).flatten().collect();
    all.sort();
    let (mut made, mut from) = (vec![], 0);
    for (first, last, new) in all {
        made.extend(&whole[from..items[first].start]);
        made.extend(new.chars());
        made.extend(whole[items[first].start..items[last].end].iter().filter(|c| **c == '\n'));
        from = items[last].end;
    }
    made.extend(&whole[from..]);
    made
}

/// Whether we wrote this for `T: Clone`.
pub fn is_for_cow(text: &[char]) -> bool {
    let mark: Text = CLONE.chars().collect();
    text.windows(mark.len()).any(|part| part == mark)
}
