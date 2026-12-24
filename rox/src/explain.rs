//! Say in plain words why a goal is open.
//!
//! Each sentence keeps to what the goal states. An expression that doesn't read as the author's own is left out.

use crate::rattle::{BY_HAND, Goal};
use crate::report::Place;

fn bits(limit: &str) -> Option<&'static str> {
    Some(match limit {
        "2 ^ 8" => "u8",
        "2 ^ 16" => "u16",
        "2 ^ 32" => "u32",
        "2 ^ 64" => "u64",
        "2 ^ 128" => "u128",
        "address_space target" => "usize",
        _ => return None,
    })
}

/// A goal's expression as the author would write it, or None.
fn own(text: &str) -> Option<String> {
    let mut text = text.trim();
    while let Some(inner) = text.strip_prefix('(').and_then(|t| t.strip_suffix(')')).filter(|t| balanced(t)) {
        text = inner.trim();
    }
    let text = re!(r"\b(?:args|loop-\w+)\.").replace_all(text, "");
    let text = re!(r"\.(?:now|old)\b").replace_all(&text, "");
    let text = re!(r"\bpos (\d+)").replace_all(&text, "${1}");
    let text = re!(r"([-+*/])ℤ").replace_all(&text, "${1}").replace('≤', "<=").replace('≡', "==");
    let text = re!(r"\blength (\w+(?:\.\w+)*)").replace_all(&text, "${1}.len()");
    let odd = re!(r"[^\w\s.+*/<=>()\-]|\w-\w|\.result|\.value|field-|\b[a-z_]\w* \w");
    if odd.is_match(&text) { None } else { Some(text.into_owned()) }
}

fn balanced(text: &str) -> bool {
    let mut depth = 0;
    for c in text.chars() {
        depth += i32::from(c == '(') - i32::from(c == ')');
        if depth < 0 {
            return false;
        }
    }
    depth == 0
}

/// Finds the author's name for one of the file's functions.
pub type Callee<'a> = &'a dyn Fn(&str) -> Option<String>;
/// The name and rule of a function that has a rule on when it panics.
pub type Ruled<'a> = &'a dyn Fn(&str) -> Option<(String, String)>;

fn when(text: Option<String>, say: impl Fn(&str) -> String) -> String {
    text.map(|t| format!(", when `{}`", say(&t))).unwrap_or_default()
}

/// Whether a goal is that a step may not panic. Rattle numbers those that would have the same name.
pub fn is_panic(goal: &Goal) -> bool {
    re!(r"-allowed(-\d+)?$").is_match(&goal.name)
}

/// Why a function may panic.
pub fn panic(goal: &Goal, callee: Callee, ruled: Ruled) -> String {
    let name = goal.name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '-').strip_suffix("-allowed").unwrap_or(&goal.name);
    let premise = goal.text.split(" → ").next().unwrap_or_default();
    let step = name.rsplit('!').next().unwrap_or_default();
    let of_macro = re!(r"^(\w+)!").captures(name);
    if let Some(own) = re!(r"^\((\S+?)-panics_only_if ").captures(premise).and_then(|c| callee(&c[1])) {
        return format!("calls `{own}`, which may panic");
    }
    if let Some(found) = of_macro.filter(|m| ["println", "print", "eprintln", "eprint"].contains(&&m[1]))
        && !re!(r"^(add|sub|mul|neg|div|rem|shl|shr|check_bound|unwrap|expect)\b").is_match(step)
    {
        return format!("`{}!` panics if the output can't be written", &found[1]);
    }
    if re!(r"assert(?:_eq|_ne)?!").is_match(name) {
        return "the assertion may fail".to_string();
    }
    if let Some(stops) = re!(r"\b(panic|unreachable|todo|unimplemented)!").captures(name) {
        return format!("may reach `{}!`", &stops[1]);
    }
    let kind = step.split('-').next().unwrap_or_default();
    match kind {
        "sub" if let Some(found) = re!(r"^\((.*) < (.*)\)$").captures(premise) => {
            let both = own(&found[1]).zip(own(&found[2])).map(|(left, right)| format!("{left} < {right}"));
            return "the subtraction may go below zero".to_string() + &when(both, str::to_string);
        }
        "add" | "sub" | "mul" | "neg" => {
            let operation = match kind {
                "add" => "addition",
                "sub" => "subtraction",
                "mul" => "multiplication",
                _ => "negation",
            };
            let what = format!("the {operation} may overflow");
            if let Some(found) = re!(r"^\(\(([^()]*)\) ≤ (.*)\)$").captures(premise) {
                return match own(&found[2]).zip(bits(&found[1])) {
                    Some((total, size)) => format!("{what}, when `{total}` doesn't fit in `{size}`"),
                    None => what,
                };
            }
            if let Some(found) = re!(r"^\(Not \(FitsBits (\d+) (.*)\)\)$").captures(premise) {
                return match own(&found[2]) {
                    Some(total) => format!("{what}, when `{total}` doesn't fit in `i{}`", &found[1]),
                    None => what,
                };
            }
            return what;
        }
        "div" | "rem" => {
            let divisor = re!(r"^\(+(.*?) ≡ (?:pos )?0\)").captures(premise).and_then(|c| own(&c[1]));
            let overflow = if premise.contains("FitsBits") { ", or overflow" } else { "" };
            return "may divide by zero".to_string() + &when(divisor, |d| format!("{d} == 0")) + overflow;
        }
        "shl" | "shr" => {
            let found = re!(r"^\((\d+) ≤ (.*)\)$").captures(premise);
            let limit = found.as_ref().map_or("", |c| c.get(1).map_or("", |m| m.as_str()));
            return "the shift may be too far".to_string() + &when(found.as_ref().and_then(|c| own(&c[2])), |by| format!("{by} >= {limit}"));
        }
        "check_bound" => {
            let found = re!(r"where index = (.*), len = length (.*)\)$").captures(premise);
            let both = found.and_then(|c| own(&c[1]).zip(own(&c[2])));
            return "the index may be out of bounds".to_string() + &when(both.map(|(index, items)| format!("{index} >= {items}.len()")), str::to_string);
        }
        "checked_subslice" | "checked_subslice_mut" => return "the slice's range may be out of bounds".to_string(),
        "unwrap" | "expect" => {
            let empty = if premise.contains("Err") {
                "an `Err`"
            } else if premise.contains("None") {
                "`None`"
            } else {
                "an empty value"
            };
            return format!("`{kind}` may meet {empty}");
        }
        _ => {}
    }
    match ruled(kind) {
        Some((name, rule)) => format!("calls `{name}`, which {rule}"),
        None => format!("`{kind}` may panic, as far as Rox can tell"),
    }
}

/// Why a function may not end.
pub fn ending(goal: &Goal, callee: Callee) -> String {
    if goal.name.ends_with("-smaller") {
        return "Rox can't prove that the loop's measure falls on each turn. Say what does with `//@ decreases`, and what else holds with `//@ invariant`"
            .to_string();
    }
    if of_invariant(goal).is_some() {
        return rule(goal);
    }
    let name = goal.name.strip_suffix("-ends").unwrap_or(&goal.name);
    let last = goal.text.rsplit(" → ").next().unwrap_or_default();
    let own = re!(r"^\(+(\S+?)-total_if ").captures(last).and_then(|c| callee(&c[1]));
    let step = name.rsplit('!').next().and_then(|n| n.split('-').next()).unwrap_or_default();
    format!("calls `{}`, which may not end", own.unwrap_or_else(|| step.to_string()))
}

/// Why AnTT can't read a rule.
pub fn refusal(message: &str) -> String {
    if let Some(found) = re!(r"^expected type `(ℕ|ℤ)`, but this has type `(ℕ|ℤ)`$").captures(message) {
        let of = if &found[2] == "ℕ" { "unsigned" } else { "signed" };
        return format!(
            "the rule mixes signed and unsigned numbers. Rox takes a variable for `usize` unless its `let` gives a type, as in `let mut n: i32`, and one of these is {of}"
        );
    }
    format!("AnTT can't read this rule: {message}")
}

/// Why Rattle has no answer about a function's body.
pub fn unread(message: &str) -> String {
    format!("Rattle can't check this yet: {message}")
}

/// Why a function isn't proved safe. `required` finds what the one function of that last name requires, as its author wrote it.
pub fn safety(goal: &Goal, required: Ruled) -> String {
    if let Some(found) = re!(r"^(.*?)-requires(?:-.*)?$").captures(&goal.name) {
        let step = found[1].rsplit('!').next().and_then(|n| n.split('-').next()).unwrap_or_default();
        if let Some((name, rule)) = required(step) {
            return format!("calls `{name}`, which {rule}, and that isn't proved here");
        }
        return format!("`{}` has a condition for safe use that isn't proved", &found[1]);
    }
    if goal.text == BY_HAND {
        return "the unsafe code here needs a proof written by hand".to_string();
    }
    format!("a step here isn't proved safe ({})", goal.name)
}

/// Whether a goal is about a loop's invariant: `init`, `preserved` or None.
pub fn of_invariant(goal: &Goal) -> Option<&str> {
    ["init", "preserved"].into_iter().find(|part| goal.name.ends_with(&format!("-{part}")))
}

/// Whether a goal is what a function ensures itself.
pub fn of_ensures(goal: &Goal) -> bool {
    goal.name == "returns" || goal.name.starts_with("returns-clause")
}

/// Why a rule isn't proved.
pub fn rule(goal: &Goal) -> String {
    match of_invariant(goal) {
        Some("init") => "Rox can't prove that the invariant holds when the loop starts".to_string(),
        Some(_) => "Rox can't prove that the invariant holds after each turn of the loop".to_string(),
        None => "Rox can't prove this rule".to_string(),
    }
}

/// Why there is no answer at all. An answer about a crate is remembered, but Rattle may have to prove it again for one that uses it, and that can
/// take longer than it may now.
pub fn failure(why: String, minutes: u32) -> String {
    if !why.contains("error: a crate that this one uses is not proved") {
        return why;
    }
    format!(
        "Rattle has to prove a crate that this one uses again, and couldn't. It may need more than the {minutes} minutes that one step could take. Try `--minutes {}`.",
        5 * minutes
    )
}

/// Why nothing was left out for these places. The first of them comes first, since that is what the author can change.
pub fn kept(stops: &[Place], why: &str, file: &str, line: usize) -> String {
    let Some(first) = stops.first() else { return format!("Rox can't leave that out: {why} ({file} line {line}).") };
    let more = match stops.len() - 1 {
        0 => String::new(),
        1 => ", and 1 more place".to_string(),
        n => format!(", and {n} more places"),
    };
    format!("Rattle can't read {} line {}: {}{more}. Rox can't leave that out: {why} ({file} line {line}).", first.file, first.line, first.message)
}
