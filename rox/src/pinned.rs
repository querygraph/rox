//! `impl<P> Stream for Pin<P> where P: DerefMut, P::Target: Stream` is for each pointer `P`. Rattle has no `Pin<P>` that is open like this:
//! there it is another name for the pinned form of one pointer. So we write such an impl out, once for `&mut` and once for `Box`.
//! Of what can be pinned there, only these are `DerefMut`.
//!
//! Neither of the two is for a `dyn`. A call on such a value goes on to the inner one there, without a word. So each method of the trait
//! has to be in the impl and do just that, and then it means the same.
use crate::source::{Text, Token, between_commas, body_or_end, closing, line_ends, on_one_line, says, tokens};

const LIFETIME: &str = "'pinned_by";
const INNER: &str = "PinnedByThis";
/// The methods that `Pin` has itself, which come before those of a trait.
const OF_PIN: [&str; 14] = [
    "as_ref",
    "as_mut",
    "as_deref_mut",
    "get_ref",
    "get_mut",
    "get_unchecked_mut",
    "map_unchecked",
    "map_unchecked_mut",
    "set",
    "deref",
    "deref_mut",
    "into_ref",
    "new",
    "clone",
];

/// An impl for each pinned pointer, by the places of its tokens.
struct Open<'a> {
    /// The parameter for the pointer.
    pointer: &'a str,
    /// Where the other parameters begin, and the `>` after them.
    others: (usize, usize),
    /// The trait with its arguments.
    of: (usize, usize),
    /// The bounds of other parameters.
    bounds: Vec<(usize, usize)>,
    block: usize,
}

fn same(one: &[Token], other: &[Token]) -> bool {
    one.len() == other.len() && one.iter().zip(other).all(|(a, b)| a.text == b.text)
}

fn texts(items: &[Token]) -> Vec<&str> {
    items.iter().map(|t| t.text.as_str()).collect()
}

/// The impl at `at`, if it is for each `Pin<P>` whose target has the same trait.
fn open(items: &[Token], at: usize) -> Option<Open<'_>> {
    // An attribute, such as a `cfg`, would be about only the first of the two.
    let is_item = at == 0 || items[at - 1].is_in(&[";", "{", "}"]);
    if !is_item || !items[at].is("impl") || !items.get(at + 1)?.is("<") || !items.get(at + 2)?.is_word() || !items.get(at + 3)?.is_in(&[",", ">"]) {
        return None;
    }
    let pointer = items[at + 2].text.as_str();
    let block = body_or_end(items, at).filter(|&b| items[b].is("{"))?;
    // The other parameters are plain names, whose bounds are in the `where`.
    let after = (at + 3..block).find(|&i| items[i].is(">"))?;
    let others = (at + 4, after);
    if after > others.0 && !items[others.0..after].iter().all(|t| t.is_word() && !t.is("const") || t.is(",")) {
        return None;
    }
    let split_at = (after + 1..block).find(|&i| items[i].is("for"))?;
    let bounds = (split_at..block).find(|&i| items[i].is("where"))?;
    let of = (after + 1, split_at);
    let [path @ .., "Pin", "<", name, ">"] = &texts(&items[split_at + 1..bounds])[..] else { return None };
    if *name != pointer
        || !path.is_empty() && !matches!(path, ["std" | "core", "::", "pin", "::"] | ["pin", "::"])
        || items[of.0..of.1].iter().any(|t| t.is(pointer))
    {
        return None;
    }
    let (mut left, mut is_ref, mut has_trait) = (vec![], false, false);
    for (from, to) in between_commas(items, bounds + 1, block) {
        let part = &items[from..to];
        if part.len() > 2 && part[0].is(pointer) && part[1].is(":") {
            let path = |t: &Token| t.is_in(&["std", "core", "ops", "marker", "::", "+", "Unpin", "Deref", "DerefMut"]);
            if !part[2..].iter().all(path) {
                return None;
            }
            is_ref |= part.iter().any(|t| t.is("DerefMut"));
        } else if part.len() > 4 && part[0].is(pointer) && says(part, 1, &["::", "Target", ":"]) {
            if has_trait || !same(&part[4..], &items[of.0..of.1]) {
                return None;
            }
            has_trait = true;
        } else if part.iter().any(|t| t.is(pointer)) {
            return None;
        } else {
            left.push((from, to));
        }
    }
    (is_ref && has_trait).then_some(Open { pointer, others, of, bounds: left, block })
}

/// The functions right in the braces at `block`, each with its name and the place of its body or `;`. None if there is more than functions and types.
fn functions(items: &[Token], block: usize) -> Option<Vec<(&str, usize, usize)>> {
    let (mut found, mut i, end) = (vec![], block + 1, closing(items, block));
    while i < end {
        if items[i].is("#") && !items[i..closing(items, i + 1)].iter().any(|t| t.is_in(&["cfg", "cfg_attr"])) {
            i = closing(items, i + 1) + 1;
        } else if items[i].is("type") {
            i = (i..end).find(|&j| items[j].is(";"))? + 1;
        } else if items[i].is("fn") {
            let body = body_or_end(items, i)?;
            found.push((items.get(i + 1)?.text.as_str(), i, body));
            i = if items[body].is("{") { closing(items, body) } else { body } + 1;
        } else {
            return None;
        }
    }
    Some(found)
}

/// Whether a function only calls the same one of the inner value, with the same arguments.
fn only_hands_on(items: &[Token], (name, at, body): (&str, usize, usize), open: &Open) -> Option<()> {
    let start = (at..body).find(|&i| items[i].is("("))?;
    let given = between_commas(items, start + 1, closing(items, start));
    let (own, others) = given.split_first()?;
    let own = texts(&items[own.0..own.1]);
    let mut arguments = vec![];
    for &(from, to) in others {
        if !items[from].is_word() || !says(&items[..to], from + 1, &[":"]) {
            return None;
        }
        arguments.extend([",", items[from].text.as_str()]);
    }
    let of: Vec<&str> = texts(&items[open.of.0..open.of.1]);
    let writes = texts(&items[body + 1..closing(items, body)]);
    let call = |start: &[&str]| [start, &["("], arguments.get(1..).unwrap_or(&[]), &[")"]].concat() == writes;
    let is_pinned = matches!(own[..], ["self", ":", "Pin", "<", "&", "mut", "Self", ">"]);
    let is_shared = own == ["&", "self"];
    let by_path = [&["<", open.pointer, "::", "Target", "as"], &of[..], &[">", "::", name, "(", "&", "*", "*", "self"], &arguments, &[")"]].concat();
    let is_fine = is_pinned
        && (call(&["self", ".", "get_mut", "(", ")", ".", "as_mut", "(", ")", ".", name]) || call(&["self", ".", "as_deref_mut", "(", ")", ".", name]))
        || is_shared && (call(&["(", "*", "*", "self", ")", ".", name]) || by_path == writes);
    is_fine.then_some(())
}

/// Whether each method of the trait, which has to be in this file, is in the impl and only hands on.
fn all_hand_on(items: &[Token], open: &Open) -> Option<()> {
    let name = items[open.of.0..open.of.1].iter().take_while(|t| !t.is("<")).last()?;
    let mut traits = (0..items.len()).filter(|&i| items[i].is("trait") && items.get(i + 1).is_some_and(|t| t.text == name.text));
    let (at, None) = (traits.next()?, traits.next()) else { return None };
    let declared = functions(items, body_or_end(items, at).filter(|&b| items[b].is("{"))?)?;
    let written = functions(items, open.block)?;
    let is_there = |(name, ..): &(&str, usize, usize)| written.iter().any(|(other, ..)| other == name) && !OF_PIN.contains(name);
    // A `dyn` can have methods of its own.
    let has_own = (1..items.len()).any(|i| items[i].is("dyn") && items[i - 1].is_in(&["impl", ">"]));
    if has_own || !declared.iter().all(is_there) {
        return None;
    }
    written.into_iter().try_for_each(|each| only_hands_on(items, each, open))
}

/// The impl for one kind of pointer. Each token is a part of the text or goes in the place of some.
fn one(whole: &[char], items: &[Token], open: &Open, is_box: bool) -> Text {
    let code = |from: usize, to: usize| -> Text { if from < to { whole[items[from].start..items[to - 1].end].to_vec() } else { vec![] } };
    let of = code(open.of.0, open.of.1);
    let mut made: Text = if is_box { "impl<".chars().collect() } else { format!("impl<{LIFETIME}, ").chars().collect() };
    made.extend(format!("{INNER}: ?Sized + ").chars());
    made.extend(&of);
    if open.others.0 < open.others.1 {
        made.extend(", ".chars());
        made.extend(code(open.others.0, open.others.1));
    }
    made.extend("> ".chars());
    made.extend(of);
    let pointer = if is_box { format!("::std::boxed::Box<{INNER}>") } else { format!("&{LIFETIME} mut {INNER}") };
    made.extend(format!(" for ::std::pin::Pin<{pointer}> ").chars());
    for (i, (from, to)) in open.bounds.iter().enumerate() {
        made.extend(if i == 0 { "where " } else { ", " }.chars());
        made.extend(code(*from, *to));
    }
    let (mut at, mut i, end) = (items[open.block].start, open.block, closing(items, open.block));
    while i <= end {
        if items[i].is(open.pointer) {
            made.extend(&whole[at..items[i].start]);
            made.extend(INNER.chars());
            i += 2;
            at = items[i].end;
        }
        i += 1;
    }
    made.extend(&whole[at..items[end].end]);
    made
}

/// The same file with each such impl written out. The first of the two stays on its lines, and the second follows on the last of them.
pub fn written_out(whole: &[char]) -> Text {
    let items = tokens(whole);
    let (mut made, mut from) = (vec![], 0);
    for at in 0..items.len() {
        let Some(open) = open(&items, at).filter(|open| all_hand_on(&items, open).is_some()) else { continue };
        let end = closing(&items, open.block);
        let only_target = |i: usize| !items[i].is(open.pointer) || says(&items, i + 1, &["::", "Target"]);
        let is_new = is_of_std(&items) && !items.iter().any(|t| t.is(LIFETIME) || t.is(INNER));
        let Some(second) = on_one_line(&one(whole, &items, &open, true)).filter(|_| is_new && (open.block..end).all(only_target)) else { continue };
        made.extend(&whole[from..items[at].start]);
        // What the header had over several lines is on one now, with those lines after it.
        let first = one(whole, &items, &open, false);
        made.extend(line_ends(&whole[items[at].start..items[open.block].start]));
        made.extend(first);
        made.push(' ');
        made.extend(second);
        from = items[end].end;
    }
    made.extend(&whole[from..]);
    made
}

/// Whether `Pin` is the one of `std` all over this file.
fn is_of_std(items: &[Token]) -> bool {
    let makes = |i: usize| items[i].is("Pin") && i > 0 && items[i - 1].is_in(&["struct", "enum", "union", "type", "trait", "mod", "as"]);
    let uses = (0..items.len()).filter(|&i| items[i].is("use")).map(|i| {
        let end = (i..items.len()).find(|&j| items[j].is(";")).unwrap_or(items.len());
        &items[i + 1..end]
    });
    let brings: Vec<&[Token]> = uses.filter(|path| path.iter().any(|t| t.is("Pin"))).collect();
    !(0..items.len()).any(makes) && !brings.is_empty() && brings.iter().all(|path| path.iter().find(|t| t.is_word()).is_some_and(|t| t.is_in(&["std", "core"])))
}

/// Whether this header is of an impl that we wrote for one pointer.
pub fn is_for_pinned(text: &[char]) -> bool {
    tokens(text).iter().any(|t| t.is(INNER))
}
