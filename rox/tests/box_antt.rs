//! Captured by the live Box test from the same package on either side
//! of a one-bit edit. A Rox checkout can exercise this without Blood.
use rox::{compare::compare, work::work};
use serde_json::{Value, json};

const GOOD: &str = include_str!("../../box-antt/tests/reports/pair.json");
const BAD: &str = include_str!("../../box-antt/tests/reports/shift31.json");
// Box be8c181, Blood 0.0.25. The kernels checked both terms, but Box
// could not tell whether the precondition admits any input.
const UNKNOWN: &str = include_str!("box/unknown.json");
// The same inputs and compiler with Box 2553b7b. Its warning was in given.
const LEGACY: &str = include_str!("box/legacy.json");

#[test]
fn an_unidentified_box_may_have_used_either_version_of_the_every_element_rule() {
    let old: Value = serde_json::from_str(LEGACY).unwrap();
    for wording in ["Callers prove it", "Who has to keep it proves it"] {
        // Earlier reports carry the rule in given without a separate warning.
        let mut report = old.clone();
        let given = &mut report["verdicts"]["functions"][0]["given"];
        given.as_array_mut().unwrap().retain(|g| !g.as_str().unwrap().contains("Box found no input"));
        let rule = given[2].as_str().unwrap().replace("Who has to keep it proves it", wording);
        given[2] = json!(rule);
        for text in [report.to_string(), report["verdicts"].to_string()] {
            let list = work(&text).unwrap();
            let job = &list["items"][0];
            assert_eq!(job["verdict"], "unknown");
            assert_eq!(job["preserve"], json!([]));
            assert_eq!(job["open"].as_array().unwrap().len(), 2);
            assert!(job["why"][0]["message"].as_str().unwrap().contains("every element"));
            let result = compare(&text, &text).unwrap();
            assert_eq!((result.exit(), result.lost, result.gained), (2, 0, 0));
            assert_eq!(result.withheld.len(), 2);
        }
    }
}

#[test]
fn withholding_a_box_proof_keeps_the_counterexample_and_unrelated_answers() {
    let rule = serde_json::from_str::<Value>(LEGACY).unwrap()["verdicts"]["functions"][0]["given"][2].clone();
    let mut bad: Value = serde_json::from_str(BAD).unwrap();
    let good: Value = serde_json::from_str(GOOD).unwrap();
    bad["functions"][0]["given"].as_array_mut().unwrap().push(rule);
    let mut other = good["functions"][0].clone();
    other["function"] = json!("words.unaffected");
    other["given"] = json!(["the caller checks every element"]);
    bad["functions"].as_array_mut().unwrap().push(other);
    let list = work(&bad.to_string()).unwrap();
    assert_eq!(list["items"].as_array().unwrap().len(), 1);
    let job = &list["items"][0];
    assert_eq!(job["verdict"], "refuted");
    assert_eq!(job["preserve"], json!([]));
    assert_eq!(job["open"][0]["verdict"], "unknown");
    assert_eq!(job["open"][1]["verdict"], "refuted");
    assert_eq!(job["why"][0], bad["functions"][0]["why"][0]);
    assert_eq!(job["why"][1]["cause"], "contract to be repeated");
}

#[test]
fn a_legacy_admission_warning_withholds_the_proof_in_both_formats() {
    let old: Value = serde_json::from_str(LEGACY).unwrap();
    let new: Value = serde_json::from_str(UNKNOWN).unwrap();
    assert_eq!(old["sources"], new["sources"]);
    assert_eq!(old["blood"], new["blood"]);
    assert_eq!(old["verdicts"]["functions"][0]["verdict"], "proved");
    let (left, right) = (old["verdicts"].to_string(), new["verdicts"].to_string());
    for (before, after) in [(LEGACY, UNKNOWN), (left.as_str(), right.as_str())] {
        let list = work(before).unwrap();
        let job = &list["items"][0];
        assert_eq!(job["verdict"], "unknown");
        assert_eq!(job["preserve"], json!([]));
        assert_eq!(job["open"], new["verdicts"]["functions"][0]["asked"]);
        assert!(job["why"][0]["message"].as_str().unwrap().contains("to be repeated"));
        for (a, b, side) in [(before, after, "before"), (after, before, "after")] {
            let result = compare(a, b).unwrap();
            assert!(!result.passed);
            assert_eq!((result.exit(), result.lost, result.gained), (2, 0, 0));
            assert_eq!(result.withheld.len(), 1);
            assert_eq!(result.withheld[0].side, side);
            assert_eq!(result.withheld[0].function, "words.at72");
        }
    }
}

#[test]
fn checked_terms_do_not_settle_whether_an_input_exists() {
    let report: Value = serde_json::from_str(UNKNOWN).unwrap();
    assert_eq!(report["sources"]["package.blood"], rox::rules::sha256(include_bytes!("box/words/package.blood")));
    assert_eq!(report["sources"]["words.blood"], rox::rules::sha256(include_bytes!("box/words/words.blood")));
    let portable = report["verdicts"].to_string();
    for text in [UNKNOWN, &portable] {
        let list = work(text).unwrap();
        let job = &list["items"][0];
        assert_eq!(job["function"], "words.at72");
        assert_eq!(job["verdict"], "unknown");
        assert_eq!(job["preserve"], json!([]));
        assert_eq!(job["open"], report["verdicts"]["functions"][0]["asked"]);
        assert_eq!(job["why"][0]["cause"], "unknown whether an input is admitted");
        assert!(job["why"][0]["message"].as_str().unwrap().contains("found no input that meets it"));
        assert!(compare(text, text).unwrap_err().contains("no proved function or claim"));
    }
}

#[test]
fn an_unsettled_precondition_cannot_preserve_a_single_proof() {
    let original: Value = serde_json::from_str(UNKNOWN).unwrap();
    for index in [0, 1] {
        let mut bad = original.clone();
        bad["verdicts"]["functions"][0]["verdict"] = json!("partial");
        bad["verdicts"]["functions"][0]["asked"][index]["verdict"] = json!("proved");
        bad["definitions"]["words.at72"]["claims"][index]["verdict"] = json!("proved");
        for (before, after) in [(&original["verdicts"], &bad["verdicts"]), (&original, &bad)] {
            let (clean, inconsistent) = (before.to_string(), after.to_string());
            let message = work(&inconsistent).unwrap_err();
            assert!(message.contains("Inconsistent Box report for words.at72"));
            assert_eq!(compare(&inconsistent, &clean).unwrap_err(), format!("Baseline: {message}"));
            assert_eq!(compare(&clean, &inconsistent).unwrap_err(), format!("Current report: {message}"));
        }
    }
}

#[test]
fn a_box_admission_question_must_agree_with_its_terms() {
    let report: Value = serde_json::from_str(UNKNOWN).unwrap();
    for (path, value) in [
        ("/verdicts/functions/0/why", json!([])),
        ("/verdicts/functions/0/why/0/cause", json!("unproved specification")),
        ("/verdicts/functions/0/why/0/line", json!(3)),
        ("/definitions/words.at72/claims/0/verdict", json!("proved")),
        ("/definitions/words.at72/claims/1/theorem", json!("boxproof.checked_safe_at72")),
        ("/definitions/words.at72/claims/1/counterexample", json!({"v":0})),
        ("/verdicts/functions/0/asked/1/text", json!("returns and satisfies ensures { r => r == v[72] }")),
    ] {
        let mut bad = report.clone();
        *bad.pointer_mut(path).unwrap() = value;
        assert!(work(&bad.to_string()).is_err(), "accepted inconsistent {path}");
    }
    let mut promoted = report;
    promoted["verdicts"]["functions"][0]["verdict"] = json!("proved");
    for i in 0..2 {
        promoted["verdicts"]["functions"][0]["asked"][i]["verdict"] = json!("proved");
        promoted["definitions"]["words.at72"]["claims"][i]["verdict"] = json!("proved");
    }
    assert!(work(&promoted.to_string()).is_err());
}

#[test]
fn blood_result_lost_then_recovered() {
    let empty = work(GOOD).unwrap();
    assert_eq!(empty["tool"], "box-antt");
    assert_eq!(empty["items"], json!([]));
    let pending = work(BAD).unwrap();
    let item = &pending["items"][0];
    assert_eq!(item["function"], "words.pair");
    assert_eq!(item["verdict"], "refuted");
    assert_eq!(item["open"][0]["verdict"], "refuted");
    assert_eq!(item["preserve"][0]["verdict"], "proved");
    assert!(item["why"][0]["message"].as_str().unwrap().contains("a = 1, b = 0"));
    let changed = compare(GOOD, BAD).unwrap();
    assert!(!changed.passed);
    assert_eq!(changed.lost, 2);
    assert_eq!(changed.proved_after, 1);
    let back = compare(BAD, GOOD).unwrap();
    assert!(back.passed);
    assert_eq!(back.gained, 2);
    assert_eq!(back.lost, 0);
}

#[test]
fn a_new_precondition_or_deleted_result_rule_is_a_loss() {
    let mut reduced: Value = serde_json::from_str(GOOD).unwrap();
    reduced["functions"][0]["asked"].as_array_mut().unwrap().pop();
    assert_eq!(compare(GOOD, &reduced.to_string()).unwrap().lost, 1);
    let mut narrower: Value = serde_json::from_str(GOOD).unwrap();
    narrower["functions"][0]["given"].as_array_mut().unwrap().push(json!("requires a < 256"));
    assert_eq!(compare(GOOD, &narrower.to_string()).unwrap().lost, 3);
}

#[test]
fn individual_blood_sites_cannot_be_promoted() {
    let mut sites: Value = serde_json::from_str(GOOD).unwrap();
    sites["tool"] = json!("box");
    let text = sites.to_string();
    assert!(work(&text).unwrap_err().contains("Blood"));
    assert!(compare(&text, &text).unwrap_err().contains("Blood"));
}
