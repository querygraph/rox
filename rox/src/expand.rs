//! What a call of a `macro_rules!` macro stands for: match it with an arm, as the compiler does, and fill in the body.
//!
//! This is for finding out what a macro writes, and nothing that it says reaches the prover. An expression, a pattern or a statement
//! ends where the token after it in the arm says, without looking into it. Where that isn't enough, there is no answer.

use crate::conditions::around;
use crate::source::{Kind, Text, Token, body_or_end, closing, line_ends, on_one_line, says, tokens};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// What one name of an arm stands for, or for each time around in `$( .. )*`.
#[derive(Clone, Debug)]
enum Bound {
    One(Vec<Token>),
    Many(Rc<Vec<Names>>),
}

type Names = BTreeMap<String, Bound>;

fn is(items: &[Token], at: usize, text: &str) -> bool {
    items.get(at).is_some_and(|t| t.is(text))
}

fn opens(token: &Token) -> bool {
    token.kind == Kind::Mark && token.is_in(&["(", "[", "{"])
}

/// What a macro got as one of these can be read apart by another macro that it is handed on to. Of the others, only the kind shows.
const OPEN: [&str; 3] = ["ident", "lifetime", "tt"];
/// The other kinds. Where a token begins and ends also says which of these it was given as, so that the tokens need no field for it.
const SHUT: [&str; 11] = ["block", "expr", "expr_2021", "item", "literal", "meta", "pat", "pat_param", "path", "stmt", "ty"];
const SHUT_AT: u32 = 50;
/// The same for a token that isn't the first of what was given.
const GOES_ON: usize = 1 << 49;

/// The kind that this token was given as, if another macro can't read it apart.
fn shut(token: &Token) -> Option<&'static str> {
    SHUT.get((token.start >> SHUT_AT).checked_sub(1)?).copied()
}

fn shut_as(given: &[Token], what: &str) -> Vec<Token> {
    let Some(count) = SHUT.iter().position(|name| *name == what) else { return given.to_vec() };
    let set = |place: usize, goes_on: usize| place & (GOES_ON - 1) | goes_on | (count + 1) << SHUT_AT;
    let each = given.iter().enumerate().map(|(i, t)| (if i == 0 { 0 } else { GOES_ON }, t));
    each.map(|(goes_on, t)| Token { start: set(t.start, goes_on), end: set(t.end, goes_on), ..t.clone() }).collect()
}

/// Whether nothing stands between two tokens.
fn joined(one: &Token, next: &Token) -> bool {
    one.end & (GOES_ON - 1) == next.start & (GOES_ON - 1)
}

/// Marks that the compiler reads as one, the longest first.
const MARKS: [&str; 21] = ["<<=", ">>=", "...", "..=", "<<", ">>", "<=", ">=", "==", "!=", "&&", "+=", "-=", "*=", "/=", "%=", "^=", "&=", "|=", "..", "<-"];

/// How many tokens from `at` on are one for the compiler.
fn length(items: &[Token], at: usize) -> usize {
    let fits = |mark: &&&str| {
        let all = items.get(at..at + mark.len());
        all.is_some_and(|all| {
            all.iter().zip(mark.chars()).all(|(t, c)| t.kind == Kind::Mark && t.text.chars().eq([c])) && all.windows(2).all(|w| joined(&w[0], &w[1]))
        })
    };
    MARKS.iter().find(fits).map_or(1, |mark| mark.len())
}

/// Whether what was given as one kind can be taken as another.
fn can_be(given: &str, what: &str) -> bool {
    given == what
        || match what {
            "expr" | "expr_2021" => ["block", "expr", "expr_2021", "literal", "path"].contains(&given),
            "ty" => given == "path",
            "path" => given == "ty",
            "literal" => given.starts_with("expr"),
            "pat" | "pat_param" => !["block", "item", "stmt"].contains(&given),
            "block" | "ident" | "lifetime" => false,
            _ => true,
        }
}

/// The `>` for the `<` at `at`.
fn angles(items: &[Token], at: usize) -> Option<usize> {
    let (mut open, mut i) = (0, at);
    while i < items.len() {
        if opens(&items[i]) {
            i = closing(items, i);
        } else {
            open += i32::from(items[i].is("<")) - i32::from(items[i].is(">"));
            if open == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

/// The end of a path at `at`. In a type, `Vec<u8>` and `Fn(u8) -> u8` need no `::`.
fn path(items: &[Token], mut at: usize, in_type: bool) -> Option<usize> {
    if is(items, at, "<") {
        at = angles(items, at)? + 1; // `<T as Trait>::Out`
    } else if !is(items, at, "::") {
        at = if items.get(at).filter(|t| t.kind == Kind::Word || t.is("$"))?.is("$") { at + 2 } else { at + 1 };
    }
    loop {
        if in_type && is(items, at, "<") {
            at = angles(items, at)? + 1;
        } else if in_type && is(items, at, "(") && is(items, closing(items, at) + 1, "->") {
            return kind(items, closing(items, at) + 2, "ty");
        } else if is(items, at, "::") && is(items, at + 1, "<") {
            at = angles(items, at + 1)? + 1;
        } else if is(items, at, "::") && items.get(at + 1).is_some_and(|t| t.kind == Kind::Word) {
            at += 2;
        } else {
            return Some(at);
        }
    }
}

fn a_type(items: &[Token], mut at: usize) -> Option<usize> {
    let first = items.get(at)?;
    match first.text.as_str() {
        "&" => {
            at += 1 + usize::from(items.get(at + 1)?.kind == Kind::Lifetime);
            a_type(items, at + usize::from(is(items, at, "mut")))
        }
        "*" => a_type(items, at + 2),
        "(" | "[" => Some(closing(items, at) + 1),
        "!" | "_" => Some(at + 1),
        "dyn" | "impl" => {
            at += 1;
            loop {
                at = if items.get(at)?.kind == Kind::Lifetime { at + 1 } else { path(items, at + usize::from(is(items, at, "?")), true)? };
                if !is(items, at, "+") {
                    return Some(at);
                }
                at += 1;
            }
        }
        "for" => a_type(items, angles(items, at + 1)? + 1),
        "fn" | "unsafe" | "extern" => {
            while !is(items, at, "(") {
                items.get(at)?;
                at += 1;
            }
            let end = closing(items, at) + 1;
            if is(items, end, "->") { a_type(items, end + 1) } else { Some(end) }
        }
        _ => path(items, at, true),
    }
}

/// The end of what a name of this kind takes at `at`.
fn kind(items: &[Token], at: usize, what: &str) -> Option<usize> {
    if let Some(given) = items.get(at).and_then(shut) {
        let end = (at + 1..items.len()).find(|&i| shut(&items[i]) != Some(given) || items[i].start & GOES_ON == 0).unwrap_or(items.len());
        match what {
            "tt" => return Some(end),
            "vis" => return Some(at),
            _ if !can_be(given, what) => return None,
            _ => {}
        }
    }
    let until = |ends: &[&str]| {
        let mut i = at;
        while i < items.len() && !(items[i].kind == Kind::Mark || items[i].kind == Kind::Word) | !items[i].is_in(ends) {
            if opens(&items[i]) {
                i = closing(items, i);
            } else if is(items, i, "::") && is(items, i + 1, "<") {
                i = angles(items, i + 1)?;
            }
            i += 1;
        }
        (i > at).then_some(i.min(items.len()))
    };
    if what == "vis" {
        let end = if is(items, at, "pub") { at + 1 } else { return Some(at) };
        let is_within = is(items, end, "(") && items.get(end + 1).is_some_and(|t| t.is_in(&["crate", "self", "super", "in"]));
        return Some(if is_within { closing(items, end) + 1 } else { end });
    }
    let first = items.get(at)?;
    match what {
        "ident" => (first.kind == Kind::Word && !first.is("_")).then_some(at + 1),
        "lifetime" => (first.kind == Kind::Lifetime).then_some(at + 1),
        "literal" => {
            let at = at + usize::from(first.is("-"));
            let is_one = |t: &Token| matches!(t.kind, Kind::Text | Kind::Raw | Kind::Char | Kind::Number) || t.is_in(&["true", "false"]);
            items.get(at).filter(|t| is_one(t)).map(|_| at + 1)
        }
        "tt" => Some(if opens(first) { closing(items, at) + 1 } else { at + length(items, at) }),
        "block" => first.is("{").then(|| closing(items, at) + 1),
        "path" => path(items, at, true),
        "ty" => a_type(items, at),
        "expr" | "expr_2021" => until(&[",", ";", "=>"]),
        "pat" => until(&["=>", ",", "=", "if", "in"]),
        "pat_param" => until(&["=>", ",", "=", "if", "in", "|"]),
        "meta" => {
            let end = path(items, at + usize::from(first.is("unsafe")), false)?;
            match items.get(end) {
                Some(t) if opens(t) => Some(closing(items, end) + 1),
                Some(t) if t.is("=") => kind(items, end + 1, "expr"),
                _ => Some(end),
            }
        }
        "item" => {
            let mut i = at;
            while is(items, i, "#") {
                i = closing(items, i + 1) + 1;
            }
            let starts =
                ["fn", "mod", "struct", "enum", "union", "use", "impl", "static", "const", "unsafe", "extern", "trait", "type", "macro_rules", "async"];
            let name = kind(items, i, "vis")?;
            if !items.get(name)?.is_in(&starts)
                && !items[name..].iter().take_while(|t| t.kind == Kind::Word || t.is("::")).count().checked_add(name).is_some_and(|i| is(items, i, "!"))
            {
                return None;
            }
            // `const A: [u8; 2] = { .. };` ends with its `;`.
            let is_value = items[name].is_in(&["static", "const", "type", "use"]) && !items.get(name + 1)?.is_in(&["fn", "unsafe", "extern", "async"]);
            if is_value {
                while !items.get(i)?.is(";") {
                    i = if opens(&items[i]) { closing(items, i) } else { i } + 1;
                }
                return Some(i + 1);
            }
            let end = body_or_end(items, name)?;
            Some(if items[end].is("{") { closing(items, end) + 1 } else { end + 1 })
        }
        _ => None,
    }
}

/// `$( .. ) sep *` at `at`: the end of its brackets, the separator, the sign, and what is after it.
fn repeated(items: &[Token], at: usize) -> Option<(usize, Option<&Token>, &str, usize)> {
    let end = closing(items, at + 1);
    let sign = |i: usize| items.get(i).filter(|t| t.is_in(&["*", "+", "?"])).map(|t| t.text.as_str());
    // `$( .. ) + *` has `+` between.
    match (sign(end + 1), sign(end + 2)) {
        (Some("+" | "?"), Some(then)) if end + 2 < items.len() && items[end + 1].end == items[end + 2].start => Some((end, items.get(end + 1), then, end + 3)),
        (Some(sign), _) => Some((end, None, sign, end + 2)),
        (None, Some(sign)) => Some((end, items.get(end + 1), sign, end + 3)),
        _ => None,
    }
}

/// Match what an arm takes with what it gets from `at` on, and give the end of that.
fn matched(arm: &[Token], given: &[Token], mut at: usize, names: &mut Names) -> Option<usize> {
    let mut i = 0;
    while i < arm.len() {
        if arm[i].is("$") && is(arm, i + 1, "(") {
            let (end, between, sign, next) = repeated(arm, i)?;
            let (inner, mut all) = (&arm[i + 2..end], vec![]);
            loop {
                let mut one = Names::new();
                let start = if all.is_empty() {
                    Some(at)
                } else {
                    between.map_or(Some(at), |t| (is(given, at, &t.text) && shut(&given[at]).is_none()).then_some(at + 1))
                };
                let Some(stop) = start.and_then(|start| matched(inner, given, start, &mut one).filter(|stop| *stop > start)) else { break };
                // `$( $a:tt )* end` isn't one that the compiler takes either.
                at = stop;
                all.push(one);
                if sign == "?" {
                    break;
                }
            }
            if sign == "+" && all.is_empty() {
                return None;
            }
            let all = Rc::new(all);
            // Each name in it is there, even if it came up no time.
            for name in inner.windows(3).filter(|w| w[0].is("$") && w[1].kind == Kind::Word && w[2].is(":")).map(|w| w[1].text.clone()) {
                names.insert(name, Bound::Many(all.clone()));
            }
            i = next;
        } else if arm[i].is("$") && is(arm, i + 2, ":") {
            let what = &arm.get(i + 3)?.text;
            let end = kind(given, at, what)?;
            names.insert(arm[i + 1].text.clone(), Bound::One(shut_as(&given[at..end], what)));
            (i, at) = (i + 4, end);
        } else if opens(&arm[i]) {
            let end = closing(arm, i);
            if !is(given, at, &arm[i].text) || shut(&given[at]).is_some() {
                return None;
            }
            let stop = closing(given, at);
            if matched(&arm[i + 1..end], &given[..stop], at + 1, names)? != stop {
                return None;
            }
            (i, at) = (end + 1, stop + 1);
        } else {
            let count = length(arm, i);
            let is_same = |n: usize| is(given, at + n, &arm[i + n].text) && shut(&given[at + n]).is_none();
            if !(0..count).all(is_same) || length(given, at) != count {
                return None;
            }
            (i, at) = (i + count, at + count);
        }
    }
    Some(at)
}

/// `$( .. )*` of a macro that this one writes: only the names of this one are filled in.
fn filled_as_is(body: &[Token], names: &Names, made: &mut Vec<Token>) {
    let mut i = 0;
    while i < body.len() {
        match body.get(i + 1).and_then(|t| names.get(&t.text)).filter(|_| body[i].is("$")) {
            Some(Bound::One(all)) => made.extend_from_slice(all),
            _ => {
                made.push(body[i].clone());
                i += 1;
                continue;
            }
        }
        i += 2;
    }
}

fn filled(body: &[Token], names: &Names, home: &str, made: &mut Vec<Token>) -> Option<()> {
    let mut i = 0;
    while i < body.len() {
        if !body[i].is("$") {
            made.push(body[i].clone());
            i += 1;
        } else if is(body, i + 1, "(") {
            let (end, between, _, next) = repeated(body, i)?;
            let inner = &body[i + 2..end];
            let used = inner.windows(2).filter(|w| w[0].is("$")).filter_map(|w| names.get(&w[1].text));
            let all = used.filter_map(|bound| if let Bound::Many(all) = bound { Some(all) } else { None }).max_by_key(|all| all.len());
            let Some(all) = all else {
                filled_as_is(&body[i..next], names, made);
                i = next;
                continue;
            };
            for (count, each) in all.iter().enumerate() {
                if count > 0 {
                    made.extend(between.cloned());
                }
                // Another name that goes around as often comes from its own place.
                let mut now = names.clone();
                for (name, bound) in names {
                    if let Bound::Many(others) = bound
                        && let Some(found) = others.get(count).and_then(|one| one.get(name))
                    {
                        now.insert(name.clone(), found.clone());
                    }
                }
                now.extend(each.clone());
                filled(inner, &now, home, made)?;
            }
            i = next;
        } else if is(body, i + 1, "crate") {
            made.push(Token { text: home.to_string(), ..body[i + 1].clone() });
            i += 2;
        } else {
            match names.get(&body.get(i + 1)?.text) {
                Some(Bound::One(all)) => made.extend_from_slice(all),
                Some(Bound::Many(_)) => return None,
                None => made.extend_from_slice(&body[i..i + 2]), // of a macro that this one writes
            }
            i += 2;
        }
    }
    Some(())
}

/// The arms of `macro_rules! name { .. }` whose bracket opens at `at`: what each takes, and its body.
pub fn arms(items: &[Token], at: usize) -> Option<Vec<(&[Token], &[Token])>> {
    let (mut found, mut i, stop) = (vec![], at + 1, closing(items, at));
    while i < stop {
        let first = closing(items, i);
        if !opens(&items[i]) || !is(items, first + 1, "=>") || !items.get(first + 2).is_some_and(opens) {
            return None;
        }
        let end = closing(items, first + 2);
        found.push((&items[i + 1..first], &items[first + 3..end]));
        i = end + 1 + usize::from(is(items, end + 1, ";"));
    }
    Some(found)
}

/// What the first arm that fits writes, with `home` for `$crate`. None if none does, as far as we can tell.
pub fn expanded(arms: &[(&[Token], &[Token])], given: &[Token], home: &str) -> Option<Vec<Token>> {
    arms.iter().find_map(|(arm, body)| {
        let (mut names, mut made) = (Names::new(), vec![]);
        matched(arm, given, 0, &mut names).filter(|end| *end == given.len())?;
        Some(filled(body, &names, home, &mut made).map(|()| made))
    })?
}

/// The same for a macro and a call in text, with a space between tokens.
pub fn shown(rules: &str, given: &str) -> Option<String> {
    let (rules, given) = (tokens(&rules.chars().collect::<Vec<_>>()), tokens(&given.chars().collect::<Vec<_>>()));
    let made = expanded(&arms(&rules, 0)?, &given, "crate")?;
    Some(made.iter().map(|t| t.text.as_str()).collect::<Vec<_>>().join(" "))
}

/// A call such as `crate_root!();` that writes modules with files of their own is replaced by what it writes, on the same line.
/// Rox and Rattle look for modules in a file, and not in what a macro writes. `macros` has what each file defines, without
/// what a `cfg` turns off. If two are left with one name, Rox can't tell which it is.
pub fn opened(whole: &[char], macros: &[(String, Text)]) -> Text {
    let items = tokens(whole);
    let is_module = |of: &[Token], i: usize| of[i].is("mod") && of.get(i + 1).is_some_and(|t| t.is_word()) && says(of, i + 2, &[";"]);
    let written = |of: &[char], name: &str| {
        let items = tokens(of);
        let at = (0..items.len()).find(|&i| items[i].is("macro_rules") && items.get(i + 2).is_some_and(|t| t.is(name)))?;
        let [(gets, writes)] = arms(&items, at + 3)?[..] else { return None };
        let is_simple = gets.is_empty() && (0..writes.len()).any(|i| is_module(writes, i)) && !(0..writes.len()).any(|i| says(writes, i, &["$", "crate"]));
        on_one_line(&of[writes.first().filter(|_| is_simple)?.start..writes.last()?.end])
    };
    let (mut made, mut at) = (vec![], 0);
    for i in 0..items.len() {
        let is_item = i == 0 || items[i - 1].is_in(&[";", "}"]);
        if !(is_item && items[i].is_word() && (says(&items, i + 1, &["!", "(", ")"]) || says(&items, i + 1, &["!", "{", "}"]))) {
            continue;
        }
        let defines = |of: &Text| tokens(of).windows(3).filter(|w| w[0].is("macro_rules") && w[2].is(&items[i].text)).count();
        let is_clear = macros.iter().map(|(_, of)| defines(of)).sum::<usize>() == 1;
        if let Some(code) = macros.iter().filter(|_| is_clear).find_map(|(_, of)| written(of, &items[i].text)) {
            made.extend(&whole[at..items[i].start]);
            made.extend(code);
            at = items[if says(&items, i + 4, &[";"]) { i + 4 } else { i + 3 }].end;
            made.extend(line_ends(&whole[items[i].start..at]));
        }
    }
    made.extend(&whole[at..]);
    made
}

/// What an argument can be for a macro's call to be replaced by what it writes. An `expr` would need brackets around it.
const PLAIN: [&str; 9] = ["ident", "item", "lifetime", "meta", "pat", "path", "tt", "ty", "vis"];
/// Added to where a token begins, so that one that a call was given never seems to stand next to one of the macro.
const GIVEN: usize = 1 << 40;

/// The macro whose rules have this place.
pub fn macro_at(text: &[char], offset: usize) -> Option<String> {
    let items = tokens(text);
    let holds = |i: &usize| says(&items, *i, &["macro_rules", "!"]) && items[*i].start <= offset;
    (0..items.len()).filter(holds).find(|&i| i + 3 < items.len() && offset < items[closing(&items, i + 3)].end).map(|i| items[i + 2].text.clone())
}

/// The files with each call of a macro replaced by the items that it writes, on the same line. None if there is no call that can be.
/// Then Rattle can say which item it refuses, and Rox sees the functions in them.
pub fn laid_out(files: &[(String, Text)], name: &str) -> Option<Vec<(String, Text)>> {
    let read: Vec<Vec<Token>> = files.iter().map(|(_, text)| tokens(text)).collect();
    let defines = |items: &[Token]| (0..items.len()).filter(|&i| says(items, i, &["macro_rules", "!", name]) && i + 3 < items.len()).collect::<Vec<_>>();
    let all: Vec<(usize, usize)> = read.iter().enumerate().flat_map(|(file, items)| defines(items).into_iter().map(move |at| (file, at))).collect();
    let (mut made, mut is_changed) = (files.to_vec(), false);
    // A macro could write one of that name, or another crate bring one in.
    if read.iter().any(|items| is_brought(items, name))
        || read.iter().any(|items| (0..items.len()).any(|i| says(items, i, &["macro_rules", "!", "$"]) || is_macro_use(items, i)))
    {
        return None;
    }
    // `use crate::*` can lead to a `use other::*` of another file.
    let takes_all = read.iter().any(|items| takes_all(items));
    for (file, items) in read.iter().enumerate() {
        // If the crate has only one, that can be in another
        // file too, but `std` or a `use other::*` could have one as well.
        let chosen = |call: usize| {
            let only = || all.first().filter(|_| all.len() == 1 && !OF_STD.contains(&name) && !takes_all).copied();
            sure(items, name, call, all.iter().all(|(of, _)| *of == file)).map(|at| (file, at)).or_else(only)
        };
        let (mut text, mut from) = (vec![], 0);
        for call in (0..items.len()).filter(|&i| items[i].is(name) && is(items, i + 1, "!") && items.get(i + 2).is_some_and(opens)) {
            let is_item = call == 0 || items[call - 1].is_in(&[";", "{", "}"]);
            let of_module = around(items, call).is_none_or(|open| open >= 2 && items[open - 2].is("mod"));
            if !is_item || !of_module || items[call].start < from {
                continue;
            }
            let end = closing(items, call + 2);
            // For a macro, a comment such as `/// this` is an attribute.
            if is_documented(&files[file].1[items[call + 2].start..items[end].end]) {
                continue;
            }
            let Some((of, at)) = chosen(call).filter(|(of, at)| !hands_on_comments(&files[*of].1, &read[*of], *at)) else { continue };
            let Some(arms) = arms(&read[of], at + 3) else { continue };
            let given: Vec<Token> = items[call + 3..end].iter().map(|t| Token { start: t.start + GIVEN, end: t.end + GIVEN, ..t.clone() }).collect();
            let Some(code) = laid_out_one(&arms, &given) else { continue };
            text.extend(&files[file].1[from..items[call].start]);
            text.extend(code);
            let last = if is(items, end + 1, ";") { end + 1 } else { end };
            from = items[last].end;
            text.extend(line_ends(&files[file].1[items[call].start..from]));
        }
        if from > 0 {
            text.extend(&files[file].1[from..]);
            (made[file].1, is_changed) = (text, true);
        }
    }
    is_changed.then_some(made)
}

/// Macros that every file has from `std`.
pub const OF_STD: [&str; 39] = [
    "addr_of",
    "assert",
    "assert_eq",
    "assert_ne",
    "cfg",
    "cfg_select",
    "column",
    "compile_error",
    "concat",
    "dbg",
    "debug_assert",
    "debug_assert_eq",
    "debug_assert_ne",
    "env",
    "eprint",
    "eprintln",
    "file",
    "format",
    "format_args",
    "include",
    "include_bytes",
    "include_str",
    "line",
    "matches",
    "module_path",
    "option_env",
    "panic",
    "pin",
    "print",
    "println",
    "ready",
    "stringify",
    "thread_local",
    "todo",
    "try",
    "unimplemented",
    "unreachable",
    "vec",
    "write",
];

/// `#[macro_use] extern crate other;`
fn is_macro_use(items: &[Token], at: usize) -> bool {
    says(items, at, &["extern", "crate"]) && at >= 2 && items[at - 1].is("]") && items[..at].iter().rev().take(8).any(|t| t.is("macro_use"))
}

/// Each `use` of a file, without the word and the `;`.
fn uses(items: &[Token]) -> impl Iterator<Item = &[Token]> {
    let starts = (0..items.len()).filter(|&i| items[i].is("use") && !is(items, i + 1, "<"));
    starts.map(|i| &items[i + 1..(i..items.len()).find(|&j| items[j].is(";")).unwrap_or(items.len())])
}

/// Whether a `use` could bring in another macro of this name. `use crate::name;` and `use name;` can't.
pub fn is_brought(items: &[Token], name: &str) -> bool {
    let is_own = |path: &[Token]| path.len() == 1 || path[0].is_in(&["crate", "self", "super"]) && !path.iter().any(|t| t.is_in(&["as", "{"]));
    uses(items).any(|path| path.iter().any(|t| t.is(name)) && !is_own(path))
}

/// Whether a `use` takes all that another crate has.
fn takes_all(items: &[Token]) -> bool {
    uses(items).any(|path| path.iter().any(|t| t.is("*")) && !path[0].is_in(&["crate", "self", "super"]))
}

/// The one macro that a call at `call` must mean, if it is in this file: it stands before the call, around it or next to it, and
/// hides any other of that name. If another file has one too, `#[macro_use] mod other;` could bring that in after it.
pub fn sure(items: &[Token], name: &str, call: usize, is_alone: bool) -> Option<usize> {
    let mut all = (0..items.len().saturating_sub(3)).filter(|&i| says(items, i, &["macro_rules", "!", name]));
    let at = all.next().filter(|_| all.next().is_none())?;
    let is_replaced = !is_alone && items[..call].iter().any(|t| t.is("macro_use"));
    (at < call && !is_replaced && all_around(items, call).starts_with(&all_around(items, at)) && !is_brought(items, name)).then_some(at)
}

/// The brackets that this is in, the outermost first.
fn all_around(items: &[Token], at: usize) -> Vec<usize> {
    let mut found = vec![];
    let mut i = 0;
    while i < at {
        if opens(&items[i]) {
            let end = closing(items, i);
            if end < at {
                i = end;
            } else {
                found.push(i);
            }
        }
        i += 1;
    }
    found
}

/// Whether some code has a comment that is an attribute for the compiler.
fn is_documented(code: &[char]) -> bool {
    let code: String = code.iter().collect();
    ["///", "/**", "//!", "/*!"].iter().any(|start| code.contains(start))
}

/// Whether the macro at `at` calls another with such a comment in it.
fn hands_on_comments(text: &[char], items: &[Token], at: usize) -> bool {
    let end = closing(items, at + 3);
    let calls = (at + 4..end).filter(|&i| items[i].is("!")).filter_map(|i| [i + 1, i + 2].into_iter().find(|&open| items.get(open).is_some_and(opens)));
    calls.into_iter().any(|open| is_documented(&text[items[open].start..items[closing(items, open)].end]))
}

/// Whether a body hands on to another macro what that one can't read apart, or writes a macro that says `$crate`. In plain text it could.
fn hands_on_shut(arm: &[Token], body: &[Token]) -> bool {
    let is_open = |name: &Token| arm.windows(4).any(|w| w[0].is("$") && w[1].text == name.text && w[2].is(":") && w[3].is_in(&OPEN));
    let calls = (0..body.len()).filter(|&i| body[i].is("!"));
    let inside = calls.filter_map(|i| [i + 1, i + 2].into_iter().find(|&open| body.get(open).is_some_and(opens))).map(|open| &body[open..closing(body, open)]);
    let has_shut = |inside: &[Token]| inside.windows(2).any(|w| w[0].is("$") && w[1].is_word() && !w[1].is("crate") && !is_open(&w[1]));
    inside.into_iter().any(has_shut) || body.iter().any(|t| t.is("macro_rules")) && body.windows(2).any(|w| w[0].is("$") && w[1].is("crate"))
}

fn laid_out_one(arms: &[(&[Token], &[Token])], given: &[Token]) -> Option<Text> {
    let fits = |(arm, _): &&(&[Token], &[Token])| matched(arm, given, 0, &mut Names::new()).is_some_and(|end| end == given.len());
    let (arm, body) = arms.iter().find(fits)?;
    let is_plain = |i: usize| !arm[i].is(":") || !arm[i - 2].is("$") || arm.get(i + 1).is_some_and(|t| t.is_in(&PLAIN));
    // `&$t` with `dyn A + B` would need brackets too.
    if !(2..arm.len()).all(is_plain) || given.iter().any(|t| t.is_in(&["dyn", "impl"])) || hands_on_shut(arm, body) {
        return None;
    }
    // A macro's own `x` is another than the `x` that it is given.
    let is_name = |t: &Token| {
        t.kind == Kind::Word
            && t.text.starts_with(|c: char| c.is_lowercase() || c == '_')
            && !t.is_in(&["as", "crate", "for", "in", "mut", "ref", "self", "super", "where", "const", "fn", "pub", "unsafe", "extern", "static"])
    };
    let own: BTreeSet<&str> = (0..body.len()).filter(|&i| is_name(&body[i]) && !(i > 0 && body[i - 1].is("$"))).map(|i| body[i].text.as_str()).collect();
    if given.iter().any(|t| is_name(t) && own.contains(t.text.as_str())) {
        return None;
    }
    let (mut text, mut last): (Text, Option<Token>) = (vec![], None);
    for token in expanded(arms, given, "crate")? {
        if token.text.contains('\n') {
            return None;
        }
        // `>>` stands as two marks.
        let is_next = last.as_ref().is_some_and(|last| joined(last, &token) && last.kind == Kind::Mark && token.kind == Kind::Mark);
        if !is_next && last.is_some() {
            text.push(' ');
        }
        text.extend(token.text.chars());
        last = Some(token);
    }
    Some(text)
}
