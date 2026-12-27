//! What Rox found about each function, as `verdicts-1`: the form in which Rox and Vox give their verdicts to other programs.
//!
//! COMMON.md in grotto describes it. The conversion from a report is grotto's crate `grotto-verdicts`, which reads only what a kept report of
//! `rox check --json` has. So whoever keeps such a report reads from it what `rox verdicts` says. A verdict here is the one that the editor shows
//! for the same answer, and `tests/verdicts.json` holds both to the same cases.

use crate::report::{Report, RuleVerdict, Verdict};
use grotto_verdicts::Verdicts;
use grotto_verdicts::rox_check::{self, Answers, Ruled};

/// The call after which a rule doesn't hold, if Rox ran one.
///
/// Rox runs only a function without a `requires`, so each input is one that the function allows. It runs what rustc builds, with the checks for
/// overflow that the claim is about, and a call that panics counts for nothing. And the call is in the report, so anybody can try it.
fn breaks(rule: &RuleVerdict) -> Option<&str> {
    rule.tested.as_ref()?.broken.as_deref()
}

/// One of the five verdicts for a function.
pub fn verdict(of: &Verdict) -> &'static str {
    let rules = of.rules.iter().map(|rule| Ruled { text: &rule.text, proved: rule.proved, is_broken: breaks(rule).is_some() }).collect();
    rox_check::verdict(&Answers { safe: of.safe, panics: of.panics, ends: of.ends, rules }).word()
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

/// The verdicts on these functions, as `verdicts-1`.
///
/// `unit` names what was checked, such as a crate with its version, and `folder` says where the crate's root file is from the folder of its
/// package. A file then has the name that other programs know: its path from the folder of the package. Refuses if a function is in a file
/// that has no such name, since a list without that function would say less than it seems to.
pub fn listed(unit: &str, folder: &str, functions: &[&Verdict], report: &Report) -> Result<Verdicts, String> {
    let unwritten = |error: serde_json::Error| error.to_string();
    let mut whole = serde_json::to_value(report).map_err(unwritten)?;
    whole["functions"] = serde_json::to_value(functions).map_err(unwritten)?;
    rox_check::verdicts(&whole, unit, folder)
}
