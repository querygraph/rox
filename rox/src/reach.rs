//! Which types of other crates some code can have values of.
//!
//! A value comes from something that the code names: a function's signature, a public field, a variant, an associated type or a macro.
//! We go by words, and take what is unclear to be within reach. A value that stays inside a private field or a private function is not.

use crate::source::{Token, body_or_end, closing, is_import};
use crate::without::is;
use std::collections::BTreeSet;

/// If the code has all of `needs`, it can also have what these words name.
struct Fact {
    needs: Vec<String>,
    gives: BTreeSet<String>,
}

/// What a macro is given or writes in place of a name.
const UNCLEAR: &str = "$";

fn word(token: &Token) -> &str {
    token.text.strip_prefix("r#").unwrap_or(&token.text)
}

fn words(items: &[Token]) -> BTreeSet<String> {
    items.iter().filter(|t| t.is_word()).map(|t| word(t).to_string()).collect()
}

/// Whether what follows a `pub` at `at` limits it, as in `pub(crate)`. The brackets of a field's type can stand there too, as in `pub (crate::A, u8)`.
fn is_limited(items: &[Token], at: usize) -> bool {
    is(items, at, "(") && (is(items, at + 1, "in") || is(items, at + 2, ")") && items[at + 1].is_in(&["crate", "self", "super"]))
}

/// Whether only its own crate can use the item, or the field, whose first own word is at `at`. In a macro, `$vis` can be anything.
fn is_private(items: &[Token], at: usize) -> bool {
    let start = (0..at).rev().find(|&i| items[i].is_in(&[";", "{", "}", ","])).map_or(0, |i| i + 1);
    let before = &items[start..at];
    if before.iter().any(|t| t.is("$")) {
        return false;
    }
    let Some(public) = before.iter().rposition(|t| t.is("pub")) else { return true };
    is_limited(before, public + 1)
}

/// Attributes, and the traits that `derive` names, that give nobody a way to a private field.
const PLAIN: [&str; 33] = [
    "Clone",
    "Copy",
    "Debug",
    "Default",
    "Eq",
    "Hash",
    "Ord",
    "PartialEq",
    "PartialOrd",
    "align",
    "all",
    "allow",
    "any",
    "cfg",
    "cfg_attr",
    "dead_code",
    "deprecated",
    "derive",
    "doc",
    "docsrs",
    "expect",
    "feature",
    "hidden",
    "inline",
    "must_use",
    "non_exhaustive",
    "not",
    "packed",
    "repr",
    "transparent",
    "unix",
    "warn",
    "C",
];

/// Whether an attribute of the item at `at` may write something that leads to its private fields.
fn is_opened(items: &[Token], at: usize) -> bool {
    let start = (0..at).rev().find(|&i| items[i].is_in(&[";", "{", "}"])).map_or(0, |i| i + 1);
    let mut i = start;
    while i < at {
        if is(items, i, "#") && is(items, i + 1, "[") {
            let end = closing(items, i + 1).min(at);
            let is_text = is(items, i + 2, "doc") || is(items, i + 2, "deprecated") || is(items, i + 2, "must_use") || is(items, i + 2, "allow");
            if !is_text && items[i + 2..end].iter().any(|t| t.is("$") || t.is_word() && !PLAIN.contains(&word(t))) {
                return true;
            }
            i = end;
        }
        i += 1;
    }
    false
}

/// Traits of `std` that take a value of the type that they are given, and hand out none. Their results have names of their own.
const TAKE: [&str; 21] = [
    "Add",
    "AddAssign",
    "BitAnd",
    "BitOr",
    "BitXor",
    "Div",
    "Extend",
    "From",
    "FromIterator",
    "Index",
    "IndexMut",
    "Mul",
    "PartialEq",
    "PartialOrd",
    "Product",
    "Rem",
    "Shl",
    "Shr",
    "Sub",
    "Sum",
    "TryFrom",
];

/// What the header of an impl between `at` and `end` gives.
fn header(items: &[Token], at: usize, end: usize) -> BTreeSet<String> {
    let mut found = words(&items[at..end]);
    let split = (at..end).rev().find(|&i| items[i].is("for") && !is(items, i + 1, "<"));
    let Some(split) = split.filter(|&split| items[at..split].iter().any(|t| t.is_in(&TAKE))) else { return found };
    let Some(name) = (at..split).rev().find(|&i| items[i].is_in(&TAKE) && (is(items, i + 1, "<") || i + 1 == split)) else { return found };
    // `From<A> for B` gives no `A`.
    let others: BTreeSet<String> = words(&items[at..name]).into_iter().chain(words(&items[split..end])).collect();
    found.retain(|word| others.contains(word));
    found
}

/// The end of a signature or a header, where its body or the next item begins.
fn end_of(items: &[Token], at: usize) -> usize {
    body_or_end(items, at).unwrap_or(items.len())
}

/// The words of the public fields in the brackets at `open`.
fn fields(items: &[Token], open: usize) -> BTreeSet<String> {
    let (end, mut found, mut start, mut i, mut depth) = (closing(items, open), BTreeSet::new(), open + 1, open + 1, 0);
    while i <= end {
        if i == end || items[i].is(",") && depth == 0 {
            let first = (start..i).find(|&at| items[at].is_in(&["pub", "$", "!"]));
            if let Some(first) = first {
                let own = (first..i).find(|&at| !items[at].is("pub")).unwrap_or(i);
                if !items[first].is("pub") || !is_limited(items, own) {
                    found.extend(words(&items[start..i]));
                }
            }
            start = i + 1;
        }
        depth += i32::from(items[i].is("<")) - i32::from(items[i].is(">") && !is(items, i - 1, "-"));
        i = if i < end && items[i].is_in(&["{", "(", "["]) { closing(items, i) } else { i } + 1;
    }
    found
}

/// Says what the impl at a place is for, up to its braces, or nothing if that isn't clear.
pub type TypeAt<'a> = dyn Fn(&[Token], usize, usize) -> Option<String> + 'a;

/// What one file of another crate gives.
fn facts(items: &[Token], type_at: &TypeAt, found: &mut Vec<Fact>) {
    let mut give = |needs: Vec<&str>, gives: BTreeSet<String>| {
        let needs = needs.into_iter().filter(|name| *name != UNCLEAR).map(str::to_string).collect();
        found.push(Fact { needs, gives });
    };
    let name_at = |i: usize| items.get(i).map_or(UNCLEAR, |t| if t.is_word() { word(t) } else { UNCLEAR });
    // The impls and traits around a place, the innermost last, and where function bodies end.
    let (mut around, mut bodies): (Vec<(usize, Option<String>, bool)>, usize) = (vec![], 0);
    for i in 0..items.len() {
        around.retain(|(end, ..)| i < *end);
        // The `impl` of a type, such as `x: impl Own`, follows other marks.
        let starts = i == 0 || !items[i - 1].is_in(&[":", "->", "<", "&", "&&", ",", "=", "mut", "dyn", "|"]) && !items[i - 1].text.starts_with('\'');
        if is_import(items, i) {
            let end = end_of(items, i);
            for at in (i..(i..items.len()).find(|&j| items[j].is(";")).unwrap_or(end)).filter(|&j| items[j].is("as")) {
                give(vec![name_at(at + 1)], [name_at(at - 1).to_string()].into());
            }
        } else if items[i].is("macro_rules") && is(items, i + 1, "!") && i + 3 < items.len() {
            give(vec![name_at(i + 2)], words(&items[i + 3..closing(items, i + 3).min(items.len())]));
        } else if items[i].is_in(&["struct", "union"]) && i + 1 < items.len() {
            let end = end_of(items, i);
            let mut gives = words(&items[i + 1..end]);
            let open = (i + 1..end).find(|&j| items[j].is("("));
            if let Some(open) = open {
                // The fields of `struct A(u8, pub B);` are in the header.
                gives = words(&items[i + 1..open]);
                gives.extend(words(&items[closing(items, open).min(end)..end]));
                gives.extend(fields(items, open));
            } else if is(items, end, "{") {
                gives.extend(fields(items, end));
            }
            if is_opened(items, i) {
                gives.extend(words(&items[i + 1..if is(items, end, "{") { closing(items, end) } else { end }.min(items.len())]));
            }
            give(vec![name_at(i + 1)], gives);
        } else if items[i].is("enum") && i + 1 < items.len() {
            let end = end_of(items, i);
            give(vec![name_at(i + 1)], words(&items[i + 1..if is(items, end, "{") { closing(items, end) } else { end }.min(items.len())]));
        } else if items[i].is_in(&["type", "const", "static"])
            && i >= bodies
            && items.get(i + 1).is_some_and(|t| t.is_word() && !t.is_in(&["fn", "unsafe", "extern", "async"]) || t.is("$"))
        {
            let end = (i..items.len()).find(|&j| items[j].is(";")).unwrap_or(items.len());
            let gives = words(&items[i + 1..end]);
            match around.last() {
                // What `Iterator` calls `Item`, nobody has to name.
                Some((_, of, _)) => give(of.as_deref().into_iter().chain((!items[i].is("type")).then(|| name_at(i + 1))).collect(), gives),
                // A public signature can name a private `type`, and the value is of what that stands for.
                None if is_private(items, i) && !items[i].is("type") => {}
                None => give(vec![name_at(i + 1)], gives),
            }
        } else if items[i].is_in(&["impl", "trait"]) && starts {
            // One in a function's body counts everywhere. What follows it in that body is then read as if it were outside.
            let block = end_of(items, i);
            if !is(items, block, "{") {
                continue;
            }
            let is_open = items[i].is("trait") || (i..block).any(|j| items[j].is("for") && !is(items, j + 1, "<"));
            let of = if items[i].is("trait") { None } else { type_at(items, i, block) };
            if items[i].is("trait") {
                give(vec![name_at(i + 1)], words(&items[i + 1..block]));
            } else {
                give(of.as_deref().into_iter().collect(), header(items, i, block));
            }
            bodies = bodies.min(i);
            around.push((closing(items, block), of, is_open));
        } else if items[i].is("fn") && i >= bodies && items.get(i + 1).is_some_and(|t| t.is_word() || t.is("$")) {
            let end = end_of(items, i);
            let gives = words(&items[i + 2..end.min(items.len()).max(i + 2)]);
            match around.last() {
                Some((_, of, is_open)) if *is_open || !is_private(items, i) => give(of.as_deref().into_iter().chain([name_at(i + 1)]).collect(), gives),
                None if !is_private(items, i) => give(vec![name_at(i + 1)], gives),
                _ => {}
            }
            if is(items, end, "{") {
                bodies = closing(items, end);
            }
        } else if items[i].is("!")
            && i >= bodies
            && i > 0
            && items[i - 1].is_word()
            && !items[i - 1].is("macro_rules")
            && items.get(i + 1).is_some_and(|t| t.is_in(&["{", "(", "["]))
        {
            // What a macro makes of its words, we can't tell.
            let mut all = words(&items[i + 2..closing(items, i + 1).max(i + 2).min(items.len())]);
            all.insert(name_at(i - 1).to_string());
            for name in &all {
                give(vec![name], all.clone());
            }
            // It can also write what a type has.
            if let Some((_, of, _)) = around.last() {
                give(of.as_deref().into_iter().collect(), all);
            }
        }
    }
}

/// All words within reach of `own`, given the files of the crates below.
pub fn reached(own: &[&[Token]], below: &[&[Token]], type_at: &TypeAt) -> BTreeSet<String> {
    let mut found: BTreeSet<String> = own.iter().flat_map(|items| words(items)).collect();
    let mut waiting = vec![];
    below.iter().for_each(|items| facts(items, type_at, &mut waiting));
    loop {
        let before = waiting.len();
        waiting.retain_mut(|fact| {
            let is_met = fact.needs.iter().all(|name| found.contains(name));
            if is_met {
                found.append(&mut fact.gives);
            }
            !is_met
        });
        if waiting.len() == before {
            return found;
        }
    }
}
