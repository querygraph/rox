//! Hold a new verdicts-1 report to what an independent baseline proved.
//!
//! Unit labels may include versions. The caller chooses comparable units and builds.
//! Identity here is only the exact file, function and question text in the reports.
//! A rename therefore removes one entry and adds another. Lines and diagnostics can move.

use grotto_verdicts::{Verdict, Verdicts};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Serialize)]
pub struct Comparison {
    pub format: &'static str,
    pub tool: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lox: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub withheld: Vec<Withheld>,
    pub before_unit: Option<String>,
    pub after_unit: Option<String>,
    pub passed: bool,
    /// Count whole functions and individual questions separately, including both in each total.
    pub proved_before: usize,
    pub proved_after: usize,
    pub lost: usize,
    pub gained: usize,
    pub changes: Vec<Change>,
    /// Portable reports omit the text of caller-facing promises.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review: Option<Vec<PromiseChange>>,
}

#[derive(Debug, Serialize)]
pub struct Withheld {
    pub side: &'static str,
    pub file: String,
    pub function: String,
    pub message: String,
}

impl Comparison {
    pub fn exit(&self) -> u8 {
        if self.withheld.is_empty() { u8::from(!self.passed) } else { 2 }
    }
}

#[derive(Debug, Serialize)]
pub struct PromiseChange {
    pub file: String,
    pub function: String,
    pub before: Option<serde_json::Value>,
    pub after: Option<serde_json::Value>,
}

#[derive(Debug, Serialize)]
pub struct Change {
    pub file: String,
    pub function: String,
    /// Null for the whole function. A null verdict means that the entry is absent.
    pub claim: Option<String>,
    pub old: Option<Verdict>,
    pub new: Option<Verdict>,
    pub reason: &'static str,
    pub lost: bool,
}

type Key<'a> = (&'a str, &'a str, Option<&'a str>);
type Entries<'a> = BTreeMap<Key<'a>, (Verdict, &'a [String])>;

pub(crate) fn entries(report: &Verdicts) -> Result<Entries<'_>, String> {
    let mut entries = Entries::new();
    for f in &report.functions {
        let key = |claim| (f.file.as_str(), f.function.as_str(), claim);
        if f.file.trim().is_empty() || f.function.trim().is_empty() || entries.insert(key(None), (f.verdict, &f.given)).is_some() {
            return Err("Missing or ambiguous function identity".into());
        }
        if report.tool == "box" && f.verdict == Verdict::Proved {
            return Err("Blood site checks cannot prove a whole function".into());
        }
        for asked in &f.asked {
            if asked.text.trim().is_empty() || entries.insert(key(Some(&asked.text)), (asked.verdict, &f.given)).is_some() {
                return Err(format!("{} {} asks {:?} twice.", f.file, f.function, asked.text));
            }
        }
    }
    Ok(entries)
}

fn promises(check: &serde_json::Value, report: &Verdicts) -> BTreeMap<(String, String), serde_json::Value> {
    report
        .functions
        .iter()
        .enumerate()
        .filter_map(|(i, f)| {
            let promise = crate::companion::promise(check, i);
            (!promise.is_null()).then(|| ((f.file.clone(), f.function.clone()), promise.clone()))
        })
        .collect()
}

/// A new assumption can invalidate an earlier proof even when both verdicts say proved.
/// Dropping assumptions is allowed. New proofs never offset losses elsewhere.
pub fn compare(before: &str, after: &str) -> Result<Comparison, String> {
    let (before, left) = crate::work::read(before).map_err(|why| format!("Baseline: {why}"))?;
    let (after, right) = crate::work::read(after).map_err(|why| format!("Current report: {why}"))?;
    if before.tool != after.tool {
        return Err(format!("Different tools: {} and {}.", before.tool, after.tool));
    }
    let mut withheld = vec![];
    let mut skip = BTreeSet::new();
    for (side, report, check) in [("before", &before, left.as_ref()), ("after", &after, right.as_ref())] {
        for (index, message) in crate::companion::repeat_lox(report, check) {
            let f = &report.functions[index];
            // The opposite side cannot gain or lose a proof against a
            // withheld answer. Keep counting other functions normally.
            skip.insert((f.file.as_str(), f.function.as_str()));
            withheld.push(Withheld { side, file: f.file.clone(), function: f.function.clone(), message });
        }
    }
    let lox = if before.tool == "lox" {
        let a = crate::companion::lox_label(left.as_ref());
        let b = crate::companion::lox_label(right.as_ref());
        if a != b && withheld.is_empty() {
            return Err(format!("Different Lox producers. Baseline {a}. Current report {b}."));
        }
        Some(if a == b { a } else { format!("{a} → {b}") })
    } else {
        None
    };
    let review = match (left, right) {
        (Some(a), Some(b)) => {
            if a["format"] != b["format"] {
                return Err("Compare reports in the same format".into());
            }
            if a["format"] == crate::claims::FORMAT {
                return crate::claims::compare(&a, &b);
            }
            if a["format"] == "rox-check-1" {
                for field in ["target", "features", "program", "uses", "verdicts_folder"] {
                    if a[field].is_null() || a[field] != b[field] {
                        return Err(format!("Different or missing Rust check field: {field}"));
                    }
                }
                for field in ["cfgs", "generated", "workspace"] {
                    if a.get(field) != b.get(field) {
                        return Err(format!("Different Rust check field: {field}"));
                    }
                }
                let (a, b) = (&a["verification"], &b["verification"]);
                for field in ["rattle", "prover_sha256", "ends", "examples", "build_scripts"] {
                    if a[field].is_null() || a[field] != b[field] {
                        return Err(format!("Different or missing verification field: {field}"));
                    }
                }
                if a.get("selected_file") != b.get("selected_file") {
                    return Err("Different file selections".into());
                }
            } else if crate::companion::identity(&a) != crate::companion::identity(&b) {
                return Err("Different companion compilers, source files or checkers".into());
            }
            let earlier = promises(&a, &before);
            let later = promises(&b, &after);
            let keys: BTreeSet<_> = earlier.keys().chain(later.keys()).collect();
            Some(
                keys.into_iter()
                    .filter(|(file, function)| !skip.contains(&(file.as_str(), function.as_str())))
                    .filter(|key| earlier.get(*key) != later.get(*key))
                    .map(|key| PromiseChange {
                        file: key.0.clone(),
                        function: key.1.clone(),
                        before: earlier.get(key).cloned(),
                        after: later.get(key).cloned(),
                    })
                    .collect::<Vec<_>>(),
            )
        }
        (None, None) => None,
        _ => return Err("Compare two check reports or two portable reports".into()),
    };
    let mut base = entries(&before).map_err(|why| format!("Baseline: {why}"))?;
    let mut now = entries(&after).map_err(|why| format!("Current report: {why}"))?;
    for all in [&mut base, &mut now] {
        all.retain(|&(file, function, _), _| !skip.contains(&(file, function)));
    }
    let count = |entries: &Entries<'_>| entries.values().filter(|(v, _)| *v == Verdict::Proved).count();
    let (proved_before, proved_after) = (count(&base), count(&now));
    if proved_before == 0 && withheld.is_empty() {
        return Err("The baseline has no proved function or claim.".into());
    }

    let mut changes = vec![];
    let mut gained = 0;
    let keys: BTreeSet<_> = base.keys().chain(now.keys()).copied().collect();
    for key @ (file, function, claim) in keys {
        let was = base.get(&key);
        let is = now.get(&key);
        let old = was.map(|e| e.0);
        let new = is.map(|e| e.0);
        let (reason, lost) = match (was, is) {
            (None, _) => ("added", false),
            (_, None) => ("missing", old == Some(Verdict::Proved)),
            _ if old != new => ("verdict changed", old == Some(Verdict::Proved)),
            (Some((_, earlier)), Some((_, later))) => {
                if later.iter().any(|g| !earlier.contains(g)) {
                    ("assumption added", old == Some(Verdict::Proved))
                } else if earlier.iter().any(|g| !later.contains(g)) {
                    ("assumption removed", false)
                } else {
                    continue;
                }
            }
        };
        if new == Some(Verdict::Proved) && old != new {
            gained += 1;
        }
        changes.push(Change { file: file.into(), function: function.into(), claim: claim.map(str::to_owned), old, new, reason, lost });
    }
    let lost = changes.iter().filter(|c| c.lost).count();
    Ok(Comparison {
        format: "rox-compare-1",
        tool: before.tool,
        lox,
        before_unit: before.unit,
        after_unit: after.unit,
        passed: withheld.is_empty() && lost == 0 && review.as_ref().is_none_or(Vec::is_empty),
        withheld,
        review,
        proved_before,
        proved_after,
        lost,
        gained,
        changes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn function(verdict: &str, given: &[&str], asked: &[(&str, &str)]) -> Value {
        let why = if verdict == "proved" { vec![] } else { vec![json!({"file":"src/f", "line":2, "cause":"reason", "message":"detail"})] };
        let asked: Vec<_> = asked.iter().map(|(text, v)| json!({"text": text, "verdict": v})).collect();
        json!({"file":"src/f", "function":"read", "line":1, "verdict":verdict, "given":given, "asked":asked, "why":why})
    }

    fn report(functions: &[Value]) -> String {
        json!({"format":"verdicts-1", "tool":"rox", "functions":functions}).to_string()
    }

    #[test]
    fn a_claim_can_be_lost_inside_a_partial_function() {
        let base = report(&[function("partial", &[], &[("safe", "proved"), ("ends", "open")])]);
        for status in ["partial", "open", "refuted", "unknown"] {
            let now = report(&[function("partial", &[], &[("ends", "proved"), ("safe", status)])]);
            let result = compare(&base, &now).unwrap();
            assert!(!result.passed);
            assert_eq!((result.proved_before, result.proved_after, result.lost, result.gained), (1, 1, 1, 1));
            assert_eq!(result.changes[0].claim.as_deref(), Some("ends"));
            assert_eq!(result.changes[1].claim.as_deref(), Some("safe"));
            assert!(result.changes[1].lost);
            assert_eq!(result.changes[1].new.unwrap().word(), status);
        }
    }

    #[test]
    fn whole_functions_count_even_without_questions() {
        let base = report(&[function("proved", &[], &[])]);
        let unknown = report(&[function("unknown", &[], &[])]);
        for now in [unknown, report(&[])] {
            let result = compare(&base, &now).unwrap();
            assert!(!result.passed);
            assert_eq!(result.lost, 1);
            assert_eq!(result.changes[0].claim, None);
        }
    }

    #[test]
    fn a_new_claim_does_not_replace_a_missing_one() {
        let base = report(&[function("proved", &[], &[("x > 0", "proved")])]);
        let now = report(&[function("proved", &[], &[("x >= 0", "proved")])]);
        let result = compare(&base, &now).unwrap();
        assert_eq!((result.lost, result.gained), (1, 1));
        assert!(!result.passed);
        let json = serde_json::to_value(result).unwrap();
        assert_eq!(json["format"], "rox-compare-1");
        assert_eq!(
            json["changes"][0],
            json!({
                "file":"src/f", "function":"read", "claim":"x > 0", "old":"proved", "new":null, "reason":"missing", "lost":true
            })
        );
    }

    #[test]
    fn moving_to_another_file_or_renaming_a_function_loses_its_proof() {
        let base = report(&[function("proved", &[], &[("safe", "proved")])]);
        for now in [base.replace("src/f", "src/g"), base.replace("read", "parse")] {
            let result = compare(&base, &now).unwrap();
            assert_eq!((result.lost, result.gained), (2, 2));
        }
    }

    #[test]
    fn a_proof_that_needs_a_new_assumption_has_been_lost() {
        let given = |g: &[&str]| report(&[function("proved", g, &[("safe", "proved")])]);
        let before = given(&["old"]);
        for after in [given(&["old", "new"]), given(&["new"])] {
            let result = compare(&before, &after).unwrap();
            assert_eq!((result.lost, result.gained), (2, 0));
            assert!(result.changes.iter().all(|c| c.lost && c.reason == "assumption added"));
        }
        assert!(compare(&before, &given(&[])).unwrap().passed);
    }

    #[test]
    fn reports_of_one_tool_may_change_order_lines_and_unit_labels() {
        for tool in ["rox", "vox", "box"] {
            let outcome = if tool == "box" { "partial" } else { "proved" };
            let before = function(outcome, &["a", "b"], &[("ends", "proved"), ("safe", "proved")]);
            let mut after = function(outcome, &["b", "a"], &[("safe", "proved"), ("ends", "proved")]);
            after["line"] = json!(47);
            let report = |unit: &str, f| json!({"tool":tool, "format":"verdicts-1", "unit":unit, "functions":[f]}).to_string();
            let result = compare(&report("lib 1", before), &report("lib 2", after)).unwrap();
            assert!(result.passed && result.changes.is_empty());
            assert_eq!(result.tool, tool);
            assert_eq!((result.before_unit.as_deref(), result.after_unit.as_deref()), (Some("lib 1"), Some("lib 2")));
        }
    }

    #[test]
    fn malformed_ambiguous_and_unrelated_inputs_are_refused() {
        let good = report(&[function("proved", &[], &[])]);
        let twice = report(&[function("proved", &[], &[("safe", "proved"), ("safe", "proved")])]);
        let inconsistent = report(&[function("proved", &[], &[("safe", "open")])]);
        for invalid in ["{".into(), good.replace("rox", "vox"), twice, inconsistent] {
            assert!(compare(&good, &invalid).is_err());
            assert!(compare(&invalid, &good).is_err());
        }
        assert!(compare(&report(&[]), &good).is_err());
        assert!(compare(&report(&[function("open", &[], &[])]), &good).is_err());
    }
}
