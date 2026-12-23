//! Settle each `cfg` in a file as Rattle does, for the marked copy, which can hold only `cfg(test)`.
//!
//! The values are the ones in Rattle's compiler/syntax/expand/src/conditions.rt. What is left out becomes
//! spaces, so every line and column stays where it was. A `cfg` whose reach Rox can't tell stays, and then
//! Rattle refuses the copy. The author's own files, which decide what is safe, keep every `cfg`.

use crate::source::{Kind, Text, Token, before, blank, body_or_end, closing, says, tokens};

fn values(name: &str) -> &'static [&'static str] {
    match name {
        "panic" => &["abort"],
        "target_abi" | "target_env" => &[""],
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
        return Some(if name == "feature" { features.iter().any(|f| f == value) } else { values(name).contains(&value) });
    }
    Some(["true", "unix", "debug_assertions"].contains(&name))
}

/// The end of a statement such as `f(x);`. None for what a comma or a bracket ends, such as a field, an argument or an arm of a `match`.
fn statement(items: &[Token], mut at: usize) -> Option<usize> {
    if !items[at].is_word() || items[at].is_in(&["if", "match", "while", "for", "loop", "unsafe", "return", "break", "continue"]) {
        return None;
    }
    loop {
        match items.get(at)?.text.as_str() {
            ";" => return Some(at),
            "(" | "[" | "{" => at = closing(items, at),
            "," | ")" | "]" | "}" | "=>" | ":" => return None,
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
    let call = first.is_word() && second.is("!");
    if first.is("{") {
        return Some(closing(items, at));
    }
    if !first.is_in(&ITEMS) && !(call && at == start) {
        return statement(items, at);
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

/// The text without the parts whose `cfg` doesn't hold.
pub fn settled(text: &[char], features: &[String]) -> Text {
    let items = tokens(text);
    // The macro of that name, unless the file has its own.
    let own = (0..items.len()).any(|i| says(&items, i, &["macro_rules", "!", "cfg_if"]));
    let (mut made, mut i) = (text.to_vec(), 0);
    let mut given = 0;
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
        // A macro may read a `cfg` in what it is given in its own way, so that stays.
        if items[i].is_word() && !items[i].is("macro_rules") && says(&items, i + 1, &["!"]) && items.get(i + 2).is_some_and(|t| t.is_in(&["(", "[", "{"])) {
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
        if i < given || !items[i].is("#") || !says(&items, opening, &["["]) || !items.get(opening + 1).is_some_and(|t| t.is_in(&["cfg", "cfg_attr"])) {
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
            blank(&mut made, before(&items, i)..items[last].end);
            i = last;
        }
        i += 1;
    }
    made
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
