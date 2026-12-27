//! What Rox found about each function, as `verdicts-1`: the form in which Rox and Vox give their verdicts to other programs.
//!
//! COMMON.md in grotto describes it, and `editors/core/test/cases/verdicts-1.json` has what a reader accepts and refuses. A verdict
//! here is the one that the editor shows for the same answer, and `tests/verdicts.json` holds both to the same cases.

use crate::ledger::{cause, unnamed};
use crate::report::{Report, RuleVerdict, Verdict};
use serde_json::{Map, Value, json};

/// A file as other programs name it, and a line in it.
type Spot = (String, usize);

/// The cause when Rattle ran out of time. Rox doesn't know in which step.
const LATE: &str = "Rattle needs too long for one step of the crate";

/// How one thing that was asked stands. None if it wasn't asked: a rule that the callers have to meet, a measure without `--ends`, or
/// panics that a rule of the function's own speaks of.
fn stands(answer: &str) -> Option<&'static str> {
    match answer {
        "yes" | "yes, if" | "never" => Some("proved"),
        "no" | "may" => Some("open"),
        "unknown" => Some("unknown"),
        _ => None,
    }
}

/// The call after which a rule doesn't hold, if Rox ran one.
///
/// Rox runs only a function without a `requires`, so each input is one that the function allows. It runs what rustc builds, with the checks for
/// overflow that the claim is about, and a call that panics counts for nothing. And the call is in the report, so anybody can try it.
fn breaks(rule: &RuleVerdict) -> Option<&str> {
    rule.tested.as_ref()?.broken.as_deref()
}

/// The rules that Rox was to prove, each with its verdict. One that a call breaks is refuted.
fn rules(of: &Verdict) -> impl Iterator<Item = (&RuleVerdict, &'static str)> {
    of.rules.iter().filter_map(|rule| Some((rule, if breaks(rule).is_some() { "refuted" } else { stands(rule.proved)? })))
}

/// What was to be proved of a function: first what Rox asks by itself, in words that never change, and then the function's rules.
fn asked(of: &Verdict) -> Vec<(&str, &'static str)> {
    let own = [("safe", of.safe), ("never panics", of.panics), ("ends", of.ends)];
    own.into_iter().filter_map(|(text, answer)| Some((text, stands(answer)?))).chain(rules(of).map(|(rule, verdict)| (rule.text.as_str(), verdict))).collect()
}

/// One of the five verdicts for a function.
pub fn verdict(of: &Verdict) -> &'static str {
    let any = |verdict: &str| rules(of).any(|(_, each)| each == verdict);
    let rest = || match (of.panics, of.ends) {
        ("may", _) => "partial",
        ("unknown", _) => "unknown",
        _ if any("unknown") => "unknown",
        // It was asked whether the function ends, and that isn't proved.
        (_, "no" | "unknown") => "partial",
        _ if of.safe == "yes, if" => "partial",
        _ => "proved",
    };
    match of.safe {
        _ if any("refuted") => "refuted",
        "no" => "open",
        "yes" | "yes, if" if any("open") => "open",
        "yes" | "yes, if" => rest(),
        _ => "unknown",
    }
}

/// A function's answer in a line, as `rox check` prints it and the editor shows it above the function.
pub fn sentence(of: &Verdict) -> String {
    let rule = |proved: &str| of.rules.iter().any(|each| each.proved == proved);
    let wrong = of.rules.iter().find_map(breaks).map(|call| format!("a rule is wrong after `{call}`"));
    if !["yes", "yes, if"].contains(&of.safe) {
        let words = if of.safe == "no" { "not proved safe" } else { "not confirmed" };
        return wrong.unwrap_or_else(|| words.to_string());
    }
    let ends = match of.ends {
        "yes" => ", always ends",
        "no" => ", may not end",
        "unknown" => ", ends not confirmed",
        _ => "",
    };
    let words = match (of.panics, wrong) {
        (_, Some(wrong)) => format!("safe, but {wrong}"),
        _ if rule("no") => "safe, but a rule isn't proved".to_string(),
        ("may", _) => of.example.as_ref().map_or("safe, may panic".to_string(), |example| format!("safe, panics on `{}`", example.call)),
        ("unknown", _) => "safe, panics not confirmed".to_string(),
        _ if rule("unknown") => "safe, but a rule isn't confirmed".to_string(),
        ("never", _) => format!("safe, never panics{ends}"),
        _ => format!("safe, {}{ends}", of.rules.iter().find(|each| each.text.starts_with("panics")).map_or("", |each| &each.text)),
    };
    let words = if of.safe == "yes, if" { words.replacen("safe", "safe if those set aside are", 1) } else { words };
    // Without this, a line could be read as safe for every caller.
    if rule("callers") { words.replacen("safe", "safe for callers that meet its `requires`", 1) } else { words }
}

/// What was taken for granted. Nobody proved it here.
fn given(of: &Verdict) -> Vec<String> {
    let mut all: Vec<String> = of.rules.iter().filter(|rule| rule.proved == "callers").map(|rule| rule.text.clone()).collect();
    if of.safe == "yes, if" {
        all.push("safe if those set aside are".to_string());
    }
    if of.assumes_type_parameters && of.panics == "never" {
        all.push("never panics if its type parameters' methods don't".to_string());
    }
    all
}

/// Whether a path means the same on another machine: it lies below its folder and is written with `/`.
fn portable(file: &str) -> bool {
    let drive = file.as_bytes().first().is_some_and(u8::is_ascii_alphabetic) && file.as_bytes().get(1) == Some(&b':');
    !(file.is_empty() || file.starts_with(['/', '\\']) || drive || file.contains('\\') || file.split('/').any(|part| part == ".."))
}

/// The other crates that a stop waits for, as it names them: with their versions.
fn waits_for(stop: &str) -> Vec<&str> {
    let needs = stop.split_once("this needs ").and_then(|(_, rest)| rest.split_once(", and Rox")).map_or("", |(needs, _)| needs);
    needs.split('`').skip(1).step_by(2).collect()
}

/// A reason: `cause` says it without the names in this code, so that it reads the same everywhere.
fn reason(cause: &str, message: &str, (file, line): &Spot) -> Value {
    json!({"cause": cause, "message": message, "file": file, "line": line})
}

/// What stands in the way of a function that isn't proved. There is always something.
///
/// `own` is where the function is, and `at` gives another place in the crate, or the function's if other programs have no name for it.
fn why(of: &Verdict, verdict: &str, report: &Report, own: &Spot, at: &dyn Fn(&str, usize) -> Spot) -> Vec<Value> {
    if verdict == "proved" {
        return vec![];
    }
    let here = |line: usize| (own.0.clone(), if line == 0 { own.1 } else { line });
    let mut all: Vec<Value> = of.reasons.iter().map(|each| reason(&unnamed(&each.message), &each.message, &here(each.line))).collect();
    for rule in &of.rules {
        if let Some(call) = breaks(rule) {
            all.push(reason("a call breaks a rule", &format!("wrong after `{call}`: {}", rule.text), &here(rule.line)));
        }
    }
    if let Some(example) = &of.example {
        all.push(reason("a call panics", &format!("`{}` panics: {}", example.call, example.message), &at(&example.file, example.line)));
    }
    // One place can stop a whole crate. Then each function of it waits for that place, and for the crates that the place names.
    if all.is_empty() && verdict == "unknown" {
        for stop in &report.refused {
            let what = if stop.message == crate::rattle::late() { LATE.to_string() } else { cause(&stop.message) };
            let said = reason(&what, &stop.message, &at(&stop.file, stop.line));
            let others = waits_for(&stop.message);
            all.extend(others.iter().map(|other| {
                let mut one = said.clone();
                one["waitsFor"] = json!(other);
                one
            }));
            if others.is_empty() {
                all.push(said);
            }
        }
    }
    // With `--ends`, Rox asks whether a function ends only if it never panics, and it can fail to find out. Rattle gives no reason for either.
    if of.ends == "unknown" && verdict != "unknown" {
        let is_asked = of.panics == "never" && !of.rules.iter().any(|rule| rule.text.starts_with("panics"));
        let (what, said) = if is_asked {
            ("ends isn't confirmed", "Rox couldn't find out whether it ends")
        } else {
            ("ends is asked only of a function that never panics", "Rox asks whether a function ends only if it never panics")
        };
        all.push(reason(what, said, own));
    }
    if all.is_empty() {
        for (text, verdict) in asked(of).into_iter().filter(|(_, verdict)| *verdict != "proved") {
            let line = of.rules.iter().find(|rule| rule.text == text).map_or(0, |rule| rule.line);
            let (what, said) = match (text, verdict) {
                ("safe", "open") => ("not proved safe", "not proved safe".to_string()),
                ("safe", _) => ("safe isn't confirmed", "whether it is safe isn't confirmed".to_string()),
                ("never panics", "open") => ("may panic", "may panic".to_string()),
                ("never panics", _) => ("panics aren't confirmed", "whether it panics isn't confirmed".to_string()),
                ("ends", "open") => ("may not end", "may not end".to_string()),
                ("ends", _) => ("ends isn't confirmed", "whether it ends isn't confirmed".to_string()),
                (rule, "open") => ("a rule isn't proved", format!("`{rule}` isn't proved")),
                (rule, _) => ("a rule isn't confirmed", format!("`{rule}` isn't confirmed")),
            };
            all.push(reason(what, &said, &here(line)));
        }
    }
    if all.is_empty() && of.safe == "yes, if" {
        all.push(reason("functions set aside", "safe if those set aside are", own));
    }
    if all.is_empty() {
        all.push(reason("no verdict", "Rox has no verdict on this function", own));
    }
    all
}

/// The verdicts on these functions, as `verdicts-1`.
///
/// `unit` names what was checked, such as a crate with its version, and `named` gives a file of it the name that other programs know: its path from
/// the folder of the package. Refuses if a function is in a file that has no such name, since a list without that function would say less than it
/// seems to.
pub fn listed(unit: &str, named: &dyn Fn(&str) -> String, functions: &[&Verdict], report: &Report) -> Result<Value, String> {
    let public = |file: &str| Some(named(file)).filter(|said| portable(said));
    let mut said = vec![];
    for of in functions {
        let Some(file) = public(&of.file) else {
            return Err(format!("{} lies outside the folder of its package, so Rox has no name for it that means the same elsewhere.", of.file));
        };
        let own = (file, of.line.max(1));
        let at = |file: &str, line: usize| match public(file).filter(|_| line > 0 && report.sources.contains_key(file)) {
            Some(said) => (said, line),
            None => own.clone(),
        };
        let found = verdict(of);
        let each: Vec<Value> = asked(of).iter().map(|(text, stands)| json!({"text": text, "verdict": stands})).collect();
        let reasons = why(of, found, report, &own, &at);
        said.push(json!({"file": own.0, "function": of.id, "line": own.1, "verdict": found, "given": given(of), "asked": each, "why": reasons}));
    }
    let mut all = Map::new();
    all.insert("format".to_string(), json!("verdicts-1"));
    all.insert("tool".to_string(), json!("rox"));
    if !unit.is_empty() {
        all.insert("unit".to_string(), json!(unit));
    }
    all.insert("functions".to_string(), Value::Array(said));
    Ok(Value::Object(all))
}
