//! Settle each `cfg` in a file as Rattle does, for the marked copy, which can hold only `cfg(test)`.
//!
//! The values are the ones in Rattle's compiler/syntax/expand/src/conditions.rt, but for `target_env`. That is empty there, and Cargo
//! builds with `gnu`. So a file that asks for it is settled in both copies. What is left out becomes
//! spaces, so every line and column stays where it was. A `cfg` whose reach Rox can't tell stays, and then
//! Rattle refuses the copy. The author's own files, which decide what is safe, keep every `cfg`.

use crate::scripts::SET;
use crate::source::{Kind, Text, Token, before, blank, body_or_end, closing, first_word, says, tokens};
use std::collections::{BTreeMap, BTreeSet};

fn values(name: &str) -> &'static [&'static str] {
    match name {
        "panic" => &["abort"],
        "target_abi" => &[""],
        "target_env" => &["gnu"],
        "target_arch" => &["x86_64"],
        "target_endian" => &["little"],
        "target_family" => &["unix"],
        "target_has_atomic" => &["8", "16", "32", "64", "ptr"],
        "target_os" => &["linux"],
        "target_pointer_width" => &["64"],
        "target_vendor" => &["unknown"],
        _ => &[],
    }
}

/// The system that these values are for. It isn't the one that Rox runs on.
pub const TARGET: &str = "x86_64-unknown-linux-gnu";

const ITEMS: [&str; 16] =
    ["fn", "mod", "struct", "enum", "union", "use", "impl", "static", "const", "unsafe", "extern", "trait", "type", "macro_rules", "let", "async"];

/// Whether a condition holds, or None if Rox can't read it. `words` is used up from the left.
fn holds(words: &mut &[Token], features: &[String]) -> Option<bool> {
    fn pop<'a>(words: &mut &'a [Token]) -> Option<&'a Token> {
        let (first, rest) = words.split_first()?;
        *words = rest;
        Some(first)
    }
    let name = pop(words)?.text.as_str();
    if says(words, 0, &["("]) {
        pop(words);
        let mut parts = vec![];
        while !words.first()?.is(")") {
            parts.push(holds(words, features)?);
            if words.first()?.is(",") {
                pop(words);
            }
        }
        pop(words);
        return match name {
            "all" => Some(parts.iter().all(|&p| p)),
            "any" => Some(parts.iter().any(|&p| p)),
            "not" => Some(!parts.iter().all(|&p| p)),
            _ => None,
        };
    }
    if says(words, 0, &["="]) {
        let value = words.get(1)?.text.trim_matches('"');
        *words = &words[2..];
        let is_set = || features.iter().any(|f| f.strip_prefix(SET).is_some_and(|set| set == format!("{name}=\"{value}\"")));
        return Some(is_set() || if name == "feature" { features.iter().any(|f| f == value) } else { values(name).contains(&value) });
    }
    Some(["true", "unix", "debug_assertions"].contains(&name) || features.iter().any(|f| f.strip_prefix(SET) == Some(name)))
}

/// The `>` for the `<` at `at`.
fn angles(items: &[Token], at: usize) -> Option<usize> {
    let mut open = 0;
    for (i, token) in items.iter().enumerate().skip(at) {
        open += i32::from(token.is("<")) - i32::from(token.is(">"));
        if open == 0 {
            return Some(i);
        }
    }
    None
}

/// The end of a call of a macro such as `a::b! { .. }`, if there is one at `at`.
fn call(items: &[Token], mut at: usize) -> Option<usize> {
    while says(items, at + 1, &["::"]) {
        at += 2;
    }
    if !items.get(at)?.is_word() || !says(items, at + 1, &["!"]) || !items.get(at + 2)?.is_in(&["(", "[", "{"]) {
        return None;
    }
    let end = closing(items, at + 2);
    match items.get(end + 1).map_or("", |t| t.text.as_str()) {
        ";" | "," => Some(end + 1),
        "." | "?" => statement(items, end + 1).or_else(|| element(items, end + 1)),
        "" | ")" | "]" | "}" => Some(end),
        _ if items[at + 2].is("{") => Some(end),
        _ => element(items, end + 1),
    }
}

/// The end of a statement such as `f(x);`. None for what a comma or a bracket ends, such as a field, an argument or an arm of a `match`.
fn statement(items: &[Token], mut at: usize) -> Option<usize> {
    if !items[at].is_word() && !items[at].is_in(&[".", "?"])
        || items[at].is_in(&["if", "match", "while", "for", "loop", "unsafe", "return", "break", "continue"])
    {
        return None;
    }
    loop {
        match items.get(at)?.text.as_str() {
            ";" => return Some(at),
            "(" | "[" | "{" => at = closing(items, at),
            "<" if items[at - 1].is("::") => at = angles(items, at)?,
            "," | ")" | "]" | "}" | "=>" | ":" => return None,
            _ => {}
        }
        at += 1;
    }
}

/// The end of an `if`, a `match` or a loop, with each `else`.
fn control(items: &[Token], mut at: usize) -> Option<usize> {
    loop {
        while !items.get(at)?.is("{") {
            if items[at].is_in(&[";", ",", ")", "]", "}", "$"]) {
                return None;
            }
            at = if items[at].is_in(&["(", "["]) { closing(items, at) } else { at } + 1;
        }
        let end = closing(items, at);
        match items.get(end + 1) {
            Some(next) if next.is("else") => at = end + 2,
            Some(next) if next.is("=") => at = end + 1, // `if let S { a } = b`
            Some(next) if next.is_in(&[".", "?", "=>"]) => return None,
            Some(next) if next.is(",") => return Some(end + 1),
            _ => return Some(end),
        }
    }
}

/// The end of an argument, a field, a variant or an arm of a `match`, with its comma if it has one.
fn element(items: &[Token], mut at: usize) -> Option<usize> {
    if items[at].is_in(&["if", "match", "while", "for", "loop"]) {
        return control(items, at);
    }
    // All that a macro gets, as in `$( #[cfg(unix)] $item )*`.
    if items[at].is("$") && items.get(at + 1)?.is_word() && items.get(at + 2)?.is_in(&[")", "}"]) {
        return Some(at + 1);
    }

    let (mut is_type, mut angles) = (false, 0);
    loop {
        match items.get(at)?.text.as_str() {
            "," if angles == 0 => return Some(at),
            ")" | "]" | "}" if angles == 0 => return Some(at - 1),
            ";" | ")" | "]" | "}" | "$" => return None,
            "=>" if says(items, at + 1, &["{"]) => {
                let end = closing(items, at + 1);
                return Some(if says(items, end + 1, &[","]) { end + 1 } else { end });
            }
            "(" | "[" | "{" => at = closing(items, at),
            "<" if at > 0 && items[at - 1].is("::") => at = self::angles(items, at)?,
            ":" => is_type = true,
            "<" if is_type => angles += 1,
            ">" if is_type && angles > 0 => angles -= 1,
            _ => {}
        }
        at += 1;
    }
}

/// The index of the last token of the item or statement at `at`, or None if we can't tell.
fn reach(items: &[Token], mut at: usize) -> Option<usize> {
    let start = at;
    if items[at].is("pub") {
        at = if items.get(at + 1)?.is("(") { closing(items, at + 1) + 1 } else { at + 1 };
    }
    let (first, second) = (items.get(at)?, items.get(at + 1)?);
    if at == start
        && !first.is("macro_rules")
        && let Some(end) = call(items, at)
    {
        return Some(end);
    }
    if first.is("{") {
        return Some(closing(items, at));
    }
    if first.is("unsafe") && second.is("{") {
        let end = closing(items, at + 1);
        return match items.get(end + 1)?.text.as_str() {
            "," | ")" | "]" => element(items, at),
            "." | "?" => statement(items, end + 1).or_else(|| element(items, at)),
            _ => Some(end),
        };
    }
    if !first.is_in(&ITEMS) {
        return statement(items, at).or_else(|| element(items, start));
    }

    if first.is_in(&["let", "use", "static", "const", "type"]) && !second.is_in(&["fn", "unsafe", "extern", "async"]) {
        let mut end = at;
        while !items.get(end)?.is(";") {
            end = if items[end].is_in(&["(", "[", "{"]) { closing(items, end) } else { end } + 1;
        }
        return Some(end);
    }
    let end = body_or_end(items, at)?;
    Some(if items[end].is("{") { closing(items, end) } else { end })
}

/// For `cfg_if! { if #[cfg(..)] { .. } else if .. else { .. } }` at `at`, the braces of the part that it stands for, or None if we can't tell.
/// Nothing holds if the two are the same.
fn chosen(items: &[Token], at: usize, features: &[String]) -> Option<(usize, usize)> {
    let (mut i, end) = (at + 3, closing(items, at + 2));
    let mut found = None;
    loop {
        let mut is_on = true;
        if says(items, i, &["if", "#", "[", "cfg", "("]) {
            let close = closing(items, i + 2);
            let mut words = &items[i + 5..close];
            is_on = holds(&mut words, features).filter(|_| words.len() == 1 || words.len() == 2 && words[0].is(","))?;
            i = close + 1;
        } else if i == at + 3 {
            return None;
        }
        if !says(items, i, &["{"]) {
            return None;
        }
        let close = closing(items, i);
        found = found.or(is_on.then_some((i, close)));
        i = close + 1;
        if i == end {
            return Some(found.unwrap_or((end, end)));
        }
        if !says(items, i, &["else"]) {
            return None;
        }
        i += 1;
    }
}

/// Blank out each item under `#[cfg(test)]` or `#[test]`, and keep every line where it was.
/// If a macro is given nothing else, it may have no rule for that, so there each item stays, with nothing in it.
pub fn without_tests(text: &[char]) -> Text {
    let items = tokens(text);
    let (mut cut, mut found, mut i) = (text.to_vec(), vec![], 0);
    while i < items.len() {
        if says(&items, i, &["#", "[", "cfg", "(", "test", ")", "]"]) || says(&items, i, &["#", "[", "test", "]"]) {
            let rest = closing(&items, i + 1) + 1;
            let mut at = rest;
            while at + 1 < items.len() && items[at].is("#") {
                at = closing(&items, at + 1) + 1;
            }
            if let Some(end) = Some(at).filter(|at| at + 1 < items.len()).and_then(|at| reach(&items, at)).filter(|&end| end < items.len()) {
                blank(&mut cut, before(&items, i)..items[end].end);
                found.push((i, rest, at, end));
                i = end;
            }
        }
        i += 1;
    }
    for i in (0..items.len()).filter(|&i| items[i].is("!") && i > 0 && items[i - 1].is_word() && !items[i - 1].is("macro_rules")) {
        let Some(open) = Some(i + 1).filter(|&o| items.get(o).is_some_and(|t| t.is_in(&["(", "[", "{"]))) else { continue };
        let given = open + 1..closing(&items, open).min(items.len());
        let within: Vec<_> = found.iter().filter(|(first, .., last)| given.contains(first) && given.contains(last)).collect();
        if !within.is_empty() && within.iter().map(|(first, .., last)| last + 1 - first).sum::<usize>() == given.len() {
            within.into_iter().for_each(|&item| hollow(text, &items, item, &mut cut));
        }
    }
    cut
}

/// Put a test back without its body, what it returns and its other attributes. It has its first token, the one after the attribute that makes
/// it a test, the first after all attributes, and its last.
fn hollow(text: &[char], items: &[Token], (first, rest, at, last): (usize, usize, usize, usize), cut: &mut [char]) {
    let all = items[first].start..items[last].end;
    cut[all.clone()].copy_from_slice(&text[all]);
    if rest < at {
        blank(cut, items[rest].start..items[at].start);
    }
    if let Some(open) = (at..last).find(|&i| items[i].is("{") && closing(items, i) == last) {
        let from = (at..open).find(|&i| items[i].is("->")).unwrap_or(open);
        blank(cut, items[from].start..items[open].start);
        blank(cut, items[open].end..items[last].start);
    }
}

/// Macros of other crates that hand on every attribute that they are given.
const PASS_ON: [&str; 1] = ["pin_project"];

/// The `{` that this is directly in.
pub fn around(items: &[Token], at: usize) -> Option<usize> {
    let mut depth = 0;
    (0..at).rev().find(|&i| {
        let is_open = items[i].is("{");
        depth += i32::from(items[i].is("}"));
        depth -= i32::from(is_open);
        is_open && depth < 0
    })
}

/// Items that a macro only hands on, without the macro: `cfg_io! { mod a; }` is `mod a;`. If it writes nothing, they go.
/// In a macro's call, the prover finds no file for a module, takes no contract, and can't say which item it refuses.
pub fn unwrapped(text: &[char], hands_on: &BTreeMap<String, bool>) -> Text {
    let (items, mut made, mut i) = (tokens(text), text.to_vec(), 0);
    while i < items.len() {
        // The name that a crate gives itself, and what kind of file it makes, say nothing about its code.
        if says(&items, i, &["#", "!", "["]) && items.get(i + 3).is_some_and(|t| t.is_in(&["crate_name", "crate_type"])) {
            blank(&mut made, items[i].start..items[closing(&items, i + 2)].end);
        }
        let is_call = items[i].is_word() && says(&items, i + 1, &["!"]) && items.get(i + 2).is_some_and(|t| t.is_in(&["(", "[", "{"]));
        if items[i].is("macro_rules") && says(&items, i + 1, &["!"]) && i + 3 < items.len() {
            i = closing(&items, i + 3);
        } else if is_call {
            let (end, is_plain) = (closing(&items, i + 2), i == 0 || items[i - 1].is_in(&[";", "{", "}"]));
            match hands_on.get(&items[i].text).filter(|_| is_plain && end < items.len()) {
                Some(writes) => {
                    let last = if says(&items, end + 1, &[";"]) && !items[i + 2].is("{") { end + 1 } else { end };
                    if *writes {
                        blank(&mut made, items[i].start..items[i + 2].end);
                        blank(&mut made, items[end].start..items[last].end);
                        i += 2;
                    } else {
                        blank(&mut made, items[i].start..items[last].end);
                        i = last;
                    }
                }
                // Another macro can read it in its own way.
                None => i = end,
            }
        }
        i += 1;
    }
    shorten_derives(&items, &mut made);
    made
}

/// `#[::core::prelude::v1::derive(..)]` is `#[derive(..)]`, whatever else has that name. The prover only knows the short one, and knows it
/// without a `use`.
fn shorten_derives(items: &[Token], made: &mut [char]) {
    for i in 1..items.len() {
        let at = if items[i].is("::") { i + 1 } else { i };
        if !(items.get(at).is_some_and(|t| t.is_in(&["core", "std"])) && says(items, at + 1, &["::", "prelude", "::", "v1", "::", "derive"])) {
            continue;
        }
        // At the start of an attribute, or in a `cfg_attr`.
        if says(items, at + 7, &["("]) && (says(items, i.saturating_sub(2), &["#", "["]) || items[i - 1].is(",")) {
            blank(made, items[i].start..items[at + 6].start);
        } else if says(items, at + 7, &[";"]) && items[i - 1].is("use") {
            let first = (0..i - 1).rev().find(|&k| items[k].is_in(&[";", "{", "}", "]"])).map_or(0, |k| k + 1);
            blank(made, items[first].start..items[at + 7].end);
        }
    }
}

/// Where a `cfg` asks for `target_env`, for which Rattle has another value than we do.
pub fn asks_env(items: &[Token]) -> Option<usize> {
    (1..items.len()).find(|&i| asks_env_at(items, i))
}

fn asks_env_at(items: &[Token], i: usize) -> bool {
    says(items, i, &["target_env", "="]) && items[i - 1].is_in(&["(", ","]) && items.get(i + 2).is_some_and(|t| t.text.starts_with('"'))
}

/// The text without the parts whose `cfg` doesn't hold.
pub fn settled(text: &[char], features: &[String], wrappers: &BTreeSet<String>) -> Text {
    let items = tokens(text);
    // The macro of that name, unless the file has its own.
    let own = (0..items.len()).any(|i| says(&items, i, &["macro_rules", "!", "cfg_if"]));
    let (mut made, mut i) = (text.to_vec(), 0);
    let (mut given, mut takes_attributes) = (0, false);
    while i < items.len() {
        if !own
            && says(&items, i, &["cfg_if", "!", "{"])
            && let Some((open, close)) = chosen(&items, i, features)
        {
            let end = closing(&items, i + 2);
            let first = if says(&items, i.saturating_sub(2), &["cfg_if", "::"]) { i - 2 } else { i };
            blank(&mut made, items[first].start..items[open].end);
            blank(&mut made, items[close].start..items[end].end);
            i = if open == close { end } else { open } + 1;
            continue;
        }
        // A macro may read a `cfg` in what it is given in its own way, so that stays, unless the macro only takes whole items.
        if items[i].is_word()
            && !items[i].is("macro_rules")
            && !wrappers.contains(&items[i].text)
            && says(&items, i + 1, &["!"])
            && items.get(i + 2).is_some_and(|t| t.is_in(&["(", "[", "{"]))
        {
            takes_attributes =
                if i < given { takes_attributes && PASS_ON.contains(&items[i].text.as_str()) } else { PASS_ON.contains(&items[i].text.as_str()) };
            given = given.max(closing(&items, i + 2));
        }
        let inner = says(&items, i, &["#", "!"]);
        if says(&items, i, &["cfg", "!", "("]) && !(i > 0 && items[i - 1].is("::")) {
            let end = closing(&items, i + 2);
            let mut words = &items[(i + 3).min(end)..end + 1];
            if let Some(is_on) = holds(&mut words, features).filter(|_| words.len() == 1 || words.len() == 2 && words[0].is(",")) {
                blank(&mut made, items[i].start..items[end].end);
                let value: Text = is_on.to_string().chars().collect();
                made[items[i].start..items[i].start + value.len()].copy_from_slice(&value);
            }
            i += 3;
            continue;
        }
        let opening = i + 1 + usize::from(inner);
        // These macros take any attributes and hand them on. Another could choose what it writes by how many there are.
        let adds_nothing = || {
            let end = closing(&items, opening);
            let mut words = items.get(opening + 3..end).unwrap_or_default();
            takes_attributes && items[opening + 1].is("cfg_attr") && !words.iter().any(|t| t.is("$")) && holds(&mut words, features) == Some(false)
        };
        if !items[i].is("#")
            || !says(&items, opening, &["["])
            || !items.get(opening + 1).is_some_and(|t| t.is_in(&["cfg", "cfg_attr"]))
            || i < given && !adds_nothing()
        {
            i += 1;
            continue;
        }
        let end = closing(&items, opening);
        let all = items.get(opening + 3..end).unwrap_or_default();
        let mut words = all;
        // In a macro, what it is given can decide. One at the end of a call or a pattern is only passed on.
        let passed_on = all.iter().any(|t| t.is("$")) || items.get(end + 1).is_some_and(|t| t.is_in(&[")", "]", "}", ","]));
        let Some(is_on) = (if passed_on { None } else { holds(&mut words, features) }) else {
            i = end + 1;
            continue;
        };
        if items[opening + 1].is("cfg_attr") {
            if !is_on {
                blank(&mut made, items[i].start..items[end].end);
            } else if says(words, 0, &[","]) {
                // Keep `#[` and `]`, and what is after the condition. Two attributes in one stay as they are.
                let rest = words.get(1..words.len() - 1).unwrap_or_default();
                if let (Some(first), Some(last), false) = (rest.first(), rest.last(), (0..rest.len()).any(|j| rest[j].is(",") && outside(rest, j))) {
                    blank(&mut made, items[opening].end..first.start);
                    blank(&mut made, last.end..items[end].start);
                }
            }
            i = end + 1;
            continue;
        }
        if inner {
            // `#![cfg(..)]` is about all that it is in: the file, or the module around it.
            if is_on {
                blank(&mut made, items[i].start..items[end].end);
            } else if let Some(open) = around(&items, i) {
                // A module goes whole, since even an empty one hides another of its name. In a function, `rustc` takes the function away.
                if open >= 2 && items[open - 2].is("mod") {
                    let close = closing(&items, open);
                    blank(&mut made, before(&items, first_word(&items, open - 2))..items[close].end);
                    i = close;
                }
                i += 1;
                continue;
            } else {
                blank(&mut made, 0..text.len());
                return made;
            }
            i = end + 1;
            continue;
        }
        if is_on {
            blank(&mut made, items[i].start..items[end].end);
            i = end + 1;
            continue;
        }
        let mut at = end + 1;
        while at + 1 < items.len() && items[at].is("#") {
            at = closing(&items, at + 1) + 1;
        }
        if let Some(last) = Some(at).filter(|at| at + 1 < items.len()).and_then(|at| reach(&items, at)).filter(|&last| last < items.len()) {
            // A macro that writes nothing isn't a value, so its body stays a block.
            let is_all = i > 1 && says(&items, i - 2, &["=>", "{"]) && items[at].is("{") && says(&items, last + 1, &["}"]);
            blank(&mut made, before(&items, i)..items[last].end);
            if is_all {
                (made[items[at].start], made[items[last].start]) = ('{', '}');
            }
            i = last;
        }
        i += 1;
    }
    without_empty_repetitions(&mut made);
    env_as_abi(&mut made);
    made
}

/// What still asks for `target_env` is in a macro's call or its body, where only the macro says what becomes of it. Rattle would read it
/// with another value. So it asks for `target_abi`, which Rattle takes to be empty as `rustc` does: `""` in place of `"gnu"`, and any other
/// name as it is, which then doesn't hold either. It has as many tokens and characters as before.
fn env_as_abi(made: &mut [char]) {
    let items = tokens(made);
    for at in (0..items.len()).filter(|&i| items[i].is_in(&["cfg", "cfg_attr"]) && says(&items, i + 1, &["("])) {
        for i in at + 2..closing(&items, at + 1).min(items.len()) {
            let Some(value) = items.get(i + 2).filter(|_| asks_env_at(&items, i)) else { continue };
            if value.is("\"\"") {
                continue; // this doesn't hold, and has no room for a name
            }
            made[items[i].start..items[i].end].copy_from_slice(&['t', 'a', 'r', 'g', 'e', 't', '_', 'a', 'b', 'i']);
            if value.is("\"gnu\"") {
                made[value.start..value.end].copy_from_slice(&['"', '"', ' ', ' ', ' ']);
            }
        }
    }
}

/// In a macro, `$( #[cfg(off)] $item )*` leaves `$( )*`, which Rust doesn't take.
fn without_empty_repetitions(made: &mut [char]) {
    loop {
        let items = tokens(made);
        let mut any = false;
        for i in (0..items.len()).filter(|&i| says(&items, i, &["$", "(", ")"])) {
            let sign = if items.get(i + 3).is_some_and(|t| t.is_in(&["*", "+", "?"])) { i + 3 } else { i + 4 };
            if items.get(sign).is_some_and(|t| t.is_in(&["*", "+", "?"])) {
                blank(made, items[i].start..items[sign].end);
                any = true;
            }
        }
        if !any {
            return;
        }
    }
}

fn outside(items: &[Token], at: usize) -> bool {
    let depth = |t: &Token| i32::from(t.is_in(&["(", "[", "{"])) - i32::from(t.is_in(&[")", "]", "}"]));
    items[..at].iter().filter(|t| t.kind == Kind::Mark).map(depth).sum::<i32>() == 0
}

/// Whether a name is in a group of a `use` that starts somewhere, as `alloc` is in `use other::{alloc::Layout}`.
fn in_group(items: &[Token], at: usize) -> bool {
    let mut i = at;
    while i > 0 {
        i -= 1;
        if items[i].is("}") {
            let mut depth = 1;
            while i > 0 && depth > 0 {
                i -= 1;
                depth += i32::from(items[i].is("}")) - i32::from(items[i].is("{"));
            }
        } else if items[i].is("{") {
            if i >= 2 && items[i - 1].is("::") && items[i - 2].is_word() {
                return true;
            }
        } else if !(items[i].is_word() || items[i].is_in(&["::", ",", "*"])) || items[i].is("use") {
            return false;
        }
    }
    false
}

/// The libraries that a crate's root brings in with `extern crate alloc;`. In every file, `crate::alloc` is then that one.
pub fn libraries(root: &[char]) -> Vec<String> {
    let items = tokens(root);
    let brought = (0..items.len()).filter(|&i| says(&items, i, &["extern", "crate"]) && says(&items, i + 3, &[";"]));
    brought.map(|i| items[i + 2].text.clone()).filter(|name| ["core", "alloc"].contains(&name.as_str())).collect()
}

/// The text as a `.rt` file can say it. There, `core` and `alloc` go by the name of `std`.
pub fn as_module(text: &[char], is_root: bool, libraries: &[String]) -> Text {
    let items = tokens(text);
    let own: Vec<&str> = items.windows(2).filter(|w| w[0].is("mod")).map(|w| w[1].text.as_str()).collect();
    let mut made = text.to_vec();
    for (i, token) in items.iter().enumerate() {
        let is_library = |at: usize| items.get(at).is_some_and(|t| t.is_in(&["core", "alloc", "std"]));
        if is_root && says(&items, i, &["#", "!", "[", "no_std", "]"]) {
            blank(&mut made, token.start..items[i + 4].end);
        } else if says(&items, i, &["#", "["])
            && items.get(i + 2).is_some_and(|t| t.is_in(&["rustfmt", "clippy", "diagnostic", "miri"]))
            && says(&items, i + 3, &["::"])
        {
            blank(&mut made, token.start..items[closing(&items, i + 1)].end); // a `.rt` file has no attributes for other tools
        } else if says(&items, i, &["extern", "crate"]) && is_library(i + 2) && says(&items, i + 3, &[";"]) {
            blank(&mut made, before(&items, i)..items[i + 3].end);
        } else if says(&items, i, &["extern", "crate"]) && is_library(i + 2) && says(&items, i + 3, &["as", "std", ";"]) {
            blank(&mut made, before(&items, i)..items[i + 5].end); // `std` has all that `core` has
        } else if token.is_in(&["core", "alloc"]) && says(&items, i + 1, &["::"]) && !own.contains(&token.text.as_str()) {
            let of_crate = i >= 2 && items[i - 1].is("::") && items[i - 2].is("crate") && !(i >= 3 && items[i - 3].is("::")) && libraries.contains(&token.text);
            if of_crate {
                blank(&mut made, items[i - 2].start..token.start);
            }
            let follows = i >= 2 && items[i - 1].is("::") && items[i - 2].is_word() || in_group(&items, i);
            if of_crate || !follows || items[i - 2].is_in(&["use", "in", "as", "return", "impl", "for", "dyn", "mut"]) {
                blank(&mut made, token.start..token.end);
                made[token.start..token.start + 3].copy_from_slice(&['s', 't', 'd']);
            }
        }
    }
    made
}
