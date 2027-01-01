//! Captured by the live Box test from the same package on either side
//! of a one-bit edit. A Rox checkout can exercise this without Blood.
use rox::{compare::compare, work::work};
use serde_json::{Value, json};

const GOOD: &str = include_str!("../../box-antt/tests/reports/pair.json");
const BAD: &str = include_str!("../../box-antt/tests/reports/shift31.json");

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

/// A whole report as Box wrote it for `search.mid` of its search example, with Blood 0.0.28.
const MID28: &str = include_str!("../../box-antt/tests/reports/mid-0.0.28.json");

#[test]
fn a_whole_report_counts_only_for_a_blood_that_was_tried() {
    let newer = include_str!("../../box-antt/tests/reports/mid-0.0.29.json");
    assert_eq!(work(newer).unwrap()["functions"], 1);
    assert!(compare(newer, newer).unwrap().passed);
    let list = work(MID28).unwrap();
    assert_eq!(list["tool"], "box-antt");
    assert_eq!(list["unit"], "search");
    assert_eq!(list["functions"], 1);
    assert_eq!(list["items"], json!([]));
    assert!(compare(MID28, MID28).unwrap().passed);
    let report: Value = serde_json::from_str(MID28).unwrap();
    assert_eq!(report["blood"]["version"], "blood 0.0.28 (#de7e0ab5, store vintage #b6a0044a)");
    // Each version by its number: none between them, none after them, and no longer number.
    for (version, known) in
        [("0.0.25", true), ("0.0.26", true), ("0.0.28", true), ("0.0.29", true), ("0.0.27", false), ("0.0.99", false), ("0.0.290", false), ("0.0.2", false)]
    {
        let mut other = report.clone();
        other["blood"]["version"] = json!(format!("blood {version} (#de7e0ab5, store vintage #b6a0044a)"));
        let text = other.to_string();
        assert_eq!(work(&text).is_ok(), known, "{version}");
        assert_eq!(compare(&text, &text).is_ok(), known, "{version}");
    }
}
