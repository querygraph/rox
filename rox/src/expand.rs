//! What a call of a `macro_rules!` macro stands for: match it with an arm, as the compiler does, and fill in the body.
//!
//! This is for finding out what a macro writes, and nothing that it says reaches the prover. An expression, a pattern or a statement
//! ends where the token after it in the arm says, without looking into it. Where that isn't enough, there is no answer.

use crate::source::{Kind, Token, body_or_end, closing, tokens};
use std::collections::BTreeMap;

/// What one name of an arm stands for, or for each time around in `$( .. )*`.
#[derive(Clone, Debug)]
enum Bound {
    One(Vec<Token>),
    Many(Vec<Names>),
}

type Names = BTreeMap<String, Bound>;

fn is(items: &[Token], at: usize, text: &str) -> bool {
    items.get(at).is_some_and(|t| t.is(text))
}

fn opens(token: &Token) -> bool {
    token.kind == Kind::Mark && token.is_in(&["(", "[", "{"])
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
        "tt" => Some(if opens(first) { closing(items, at) + 1 } else { at + 1 }),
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
                let start = if all.is_empty() { Some(at) } else { between.map_or(Some(at), |t| is(given, at, &t.text).then_some(at + 1)) };
                let Some(stop) = start.and_then(|start| matched(inner, given, start, &mut one).filter(|stop| *stop > start)) else { break };
                // `$( $a:tt )* end` isn't one that the compiler takes either.
                (at, all) = (stop, [all, vec![one]].concat());
                if sign == "?" {
                    break;
                }
            }
            if sign == "+" && all.is_empty() {
                return None;
            }
            // Each name in it is there, even if it came up no time.
            for name in inner.windows(3).filter(|w| w[0].is("$") && w[1].kind == Kind::Word && w[2].is(":")).map(|w| w[1].text.clone()) {
                names.insert(name, Bound::Many(all.clone()));
            }
            i = next;
        } else if arm[i].is("$") && is(arm, i + 2, ":") {
            let end = kind(given, at, &arm.get(i + 3)?.text)?;
            names.insert(arm[i + 1].text.clone(), Bound::One(given[at..end].to_vec()));
            (i, at) = (i + 4, end);
        } else if opens(&arm[i]) {
            let end = closing(arm, i);
            if !is(given, at, &arm[i].text) {
                return None;
            }
            let stop = closing(given, at);
            if matched(&arm[i + 1..end], &given[..stop], at + 1, names)? != stop {
                return None;
            }
            (i, at) = (end + 1, stop + 1);
        } else {
            if !is(given, at, &arm[i].text) {
                return None;
            }
            (i, at) = (i + 1, at + 1);
        }
    }
    Some(at)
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
            let all = used.filter_map(|bound| if let Bound::Many(all) = bound { Some(all) } else { None }).max_by_key(|all| all.len())?;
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
            let Bound::One(all) = names.get(&body.get(i + 1)?.text)? else { return None };
            made.extend_from_slice(all);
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
