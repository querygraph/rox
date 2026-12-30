//! A portable verdict report is enough to triage a problem. When a tool
//! supplies its native report too, insist the two tell the same story.
use rox::{compare::compare, work::work};
use serde_json::{Value, json};

// Captured with Lox 0.1.0, FTLC 0.4.24 and the two kernels on Apple silicon.
// The implementation changed from returning 100 to 99, keeping the same rule.
const GOOD: &str = include_str!("lox/before.json");
const BAD: &str = include_str!("lox/after.json");
const PAGES: &str = include_str!("../../box/tests/samples/pages/check.json");

// Controlled records for testing the version boundary. The two actual
// captures above have no Lox version and must stay that way.
fn labelled(text: &str, version: &str) -> String {
    let mut report: Value = serde_json::from_str(text).unwrap();
    report["lox"] = json!({"version":version,"commit":null});
    report.to_string()
}

#[test]
fn require_a_lox_identity_separate_from_the_compiler() {
    let mut report: Value = serde_json::from_str(GOOD).unwrap();
    let commit = "c".repeat(40);
    report["version"] = json!("0.1.1");
    assert_eq!(work(&report.to_string()).unwrap()["scope"]["lox"], "Lox version unknown");
    for producer in [
        json!("0.1.1"),
        json!({"version":"0.1.1"}),
        json!({"version":"0.1.1","commit":"123"}),
        json!({"version":"0.1.1","commit":"x".repeat(40)}),
        json!({"version":"0.1.1","commit":"A".repeat(40)}),
        json!({"version":"0.1.1-pre","commit":null}),
        json!({"version":"0.1.01","commit":null}),
    ] {
        report["lox"] = producer;
        let list = work(&report.to_string()).unwrap();
        assert_eq!(list["scope"]["lox"], "Lox version unknown");
        assert_eq!(list["items"][0]["verdict"], "unknown");
    }
    for version in ["0.1.1", "0.1.10", "0.2.0", "1.0.0"] {
        report["lox"] = json!({"version":version,"commit":commit});
        let list = work(&report.to_string()).unwrap();
        assert_eq!(list["scope"]["lox"], format!("Lox {version} ({commit})"));
        assert_eq!(list["items"], json!([]));
        assert!(compare(&report.to_string(), &labelled(GOOD, version)).is_err());
    }
}

#[test]
fn an_old_inline_proof_becomes_work_and_cannot_back_a_comparison() {
    let native: Value = serde_json::from_str(GOOD).unwrap();
    let portable = native["verdicts"].to_string();
    for (text, label) in [
        (GOOD.into(), "Lox version unknown"),
        (portable, "Lox version unknown"),
        (labelled(GOOD, "0.1.0"), "Lox 0.1.0 (commit unknown)"),
        (labelled(GOOD, "unknown"), "Lox version unknown"),
    ] {
        let list = work(&text).unwrap();
        assert_eq!(list["scope"]["lox"], label);
        assert_eq!(list["report_sha256"], rox::rules::sha256(text.as_bytes()));
        let job = &list["items"][0];
        assert_eq!(job["function"], "limit");
        assert_eq!(job["verdict"], "unknown");
        assert_eq!(job["preserve"], json!([]));
        assert_eq!(job["open"][0]["verdict"], "unknown");
        assert_eq!(job["open"][0]["text"], native["functions"][0]["asked"][0]);
        assert!(job["why"][0]["message"].as_str().unwrap().contains("to be repeated"));
        let refusal = compare(&text, &text).unwrap();
        assert_eq!((refusal.exit(), refusal.passed, refusal.lost, refusal.gained), (2, false, 0, 0));
        assert_eq!((refusal.proved_before, refusal.proved_after), (0, 0));
        assert_eq!(refusal.withheld.len(), 2);
        for (why, side) in refusal.withheld.iter().zip(["before", "after"]) {
            assert_eq!((why.side, why.file.as_str(), why.function.as_str()), (side, "volume.cpp", "limit"));
            assert!(why.message.contains(label) && why.message.contains("to be repeated"));
        }
    }
    let mixed = compare(&labelled(GOOD, "0.1.1"), GOOD).unwrap();
    assert_eq!((mixed.exit(), mixed.lost, mixed.withheld.len()), (2, 0, 1));
    assert_eq!(mixed.withheld[0].side, "after");
    let list = work(BAD).unwrap();
    assert_eq!(list["scope"]["lox"], "Lox version unknown");
    assert_eq!(list["items"][0]["verdict"], "refuted");
    assert!(list["items"][0]["why"][0]["message"].as_str().unwrap().contains("101"));
}

#[test]
fn a_portable_safety_question_cannot_restore_an_old_inline_proof() {
    let mut report = serde_json::from_str::<Value>(GOOD).unwrap()["verdicts"].clone();
    let f = &mut report["functions"][0];
    f["asked"][0]["text"] = json!("all evaluated operations are defined");
    f["given"] = json!(["requires x < 10u"]);
    // A portable export has no producer version, even when it has a unit label.
    report["unit"] = json!("Lox 0.1.1");
    let work = work(&report.to_string()).unwrap();
    assert_eq!(work["scope"]["lox"], "Lox version unknown");
    assert_eq!(work["items"][0]["given"], json!(["requires x < 10u"]));
    assert_eq!(work["items"][0]["open"][0]["verdict"], "unknown");
    assert_eq!(work["items"][0]["preserve"], json!([]));
}

#[test]
fn only_a_separate_spec_escapes_the_inline_rule_check() {
    let mut report: Value = serde_json::from_str(GOOD).unwrap();
    let question = "equals Spec.subject on every input";
    report["functions"][0]["asked"][0] = json!(question);
    report["verdicts"]["functions"][0]["asked"][0]["text"] = json!(question);
    // Changing the question alone leaves the inline contract in the native report.
    assert_eq!(work(&report.to_string()).unwrap()["items"][0]["verdict"], "unknown");
    report["functions"][0]["rule"]["contract"]["rules"] = json!([question]);
    for text in [report.to_string(), report["verdicts"].to_string()] {
        assert_eq!(work(&text).unwrap()["items"], json!([]));
        let diff = compare(&text, &text).unwrap();
        assert!(diff.passed);
        assert_eq!(diff.lox.as_deref(), Some("Lox version unknown"));
    }
}

#[test]
fn withholding_one_contract_does_not_hide_a_loss_on_another_function() {
    let mut baseline = serde_json::from_str::<Value>(GOOD).unwrap()["verdicts"].clone();
    let mut other = baseline["functions"][0].clone();
    other["function"] = json!("cap");
    other["asked"][0]["text"] = json!("equals Spec.cap on every input");
    baseline["functions"].as_array_mut().unwrap().push(other);
    let current = serde_json::from_str::<Value>(BAD).unwrap()["verdicts"].clone();
    let result = compare(&baseline.to_string(), &current.to_string()).unwrap();
    assert_eq!((result.exit(), result.lost, result.gained), (2, 2, 0));
    assert_eq!(result.withheld.len(), 1);
    assert_eq!(result.withheld[0].function, "limit");
    assert!(result.changes.iter().all(|change| change.function == "cap"));
}

#[test]
fn unnamed_reference_conditions_reach_the_work_list_without_rewording() {
    let mut report: Value = serde_json::from_str(GOOD).unwrap();
    let condition = "parameter 1 denotes a live, initialized object with stable contents";
    report["functions"][0]["rule"]["contract"]["domain"] = json!([condition]);
    assert!(work(&report.to_string()).is_err());
    for key in ["/functions/0/given", "/verdicts/functions/0/given"] {
        *report.pointer_mut(key).unwrap() = json!([condition]);
    }
    assert_eq!(work(&report.to_string()).unwrap()["items"][0]["given"], json!([condition]));
    let requires = "requires level < 9u";
    report["functions"][0]["rule"]["contract"]["rules"].as_array_mut().unwrap().insert(0, json!(requires));
    assert!(work(&report.to_string()).is_err());
    report["functions"][0]["given"] = json!([requires, condition]);
    report["verdicts"]["functions"][0]["given"] = json!([requires, condition]);
    let old = work(&report.to_string()).unwrap();
    assert_eq!(old["items"][0]["given"], json!([requires, condition]));
    assert!(old["scope"].get("proved_under").is_none());
    let current = work(&labelled(&report.to_string(), "0.1.1")).unwrap();
    assert_eq!(current["items"], json!([]));
    let conditional = &current["scope"]["proved_under"][0];
    assert_eq!(conditional["given"], json!([requires, condition]));
    assert_eq!(conditional["function"], "limit");
    assert_eq!(conditional["asked"], report["verdicts"]["functions"][0]["asked"]);
    for bad in [json!([]), json!([""]), json!(["parameter 2"]), json!([null]), Value::Null] {
        report["functions"][0]["rule"]["contract"]["domain"] = bad;
        assert!(work(&report.to_string()).is_err());
    }
}

#[test]
fn limit_refuted_at_101_then_restored() {
    let baseline = labelled(GOOD, "0.1.1");
    let changed = labelled(BAD, "0.1.1");
    assert_eq!(work(&baseline).unwrap()["items"], json!([]));
    let bad: Value = serde_json::from_str(BAD).unwrap();
    let list = work(&changed).unwrap();
    assert_eq!(list["tool"], "lox");
    assert_eq!(list["scope"]["lox"], "Lox 0.1.1 (commit unknown)");
    assert_eq!(list["items"][0]["function"], "limit");
    assert_eq!(list["items"][0]["source"]["sha256"], bad["source"]);
    assert!(list["items"][0]["why"][0]["message"].as_str().unwrap().contains("101"));
    let lost = compare(&baseline, &changed).unwrap();
    assert_eq!((lost.passed, lost.lost), (false, 2));
    assert_eq!(compare(&changed, &baseline).unwrap_err(), "The baseline has no proved function or claim.");
    assert!(compare(&baseline, &baseline).unwrap().passed);
    assert!(compare(&baseline, &bad["verdicts"].to_string()).is_err());
}

#[test]
fn lox_requires_the_actual_selection_compiler_and_kernel_identities() {
    let baseline = labelled(GOOD, "0.1.1");
    let original: Value = serde_json::from_str(&baseline).unwrap();
    for field in [
        "/functions/0/verdict",
        "/functions/0/evidence/kernels",
        "/functions/0/evidence/tools",
        "/functions/0/evidence/sha256/kernels.log",
        "/verdicts/functions/0/function",
        "/source",
        "/status",
        "/verdicts/tool",
    ] {
        let mut other = original.clone();
        *other.pointer_mut(field).unwrap() = json!("stale");
        assert!(work(&other.to_string()).is_err(), "{field}");
    }
    let mut other = original.clone();
    other["compiler"] = json!("e".repeat(64));
    assert!(compare(&baseline, &other.to_string()).is_err());
    other = original;
    other["functions"][0]["rule"]["digest"] = json!("f".repeat(64));
    let comparison = compare(&baseline, &other.to_string()).unwrap();
    assert!(!comparison.passed);
    assert_eq!(comparison.review.unwrap().len(), 1);
}

#[test]
fn the_site_count_agrees_with_the_question_and_source() {
    let mut detail: Value = serde_json::from_str(PAGES).unwrap();
    let list = work(PAGES).unwrap();
    assert_eq!(list["tool"], "box");
    assert_eq!(list["items"].as_array().unwrap().len(), 4);
    assert_eq!(list["scope"]["sources"], detail["sources"]);
    detail["functions"][0]["checks"]["remaining"] = json!(0);
    assert!(work(&detail.to_string()).is_err());
    // Proved sites say nothing about a stronger question.
    let mut label: Value = serde_json::from_str(PAGES).unwrap();
    label["verdicts"]["functions"][0]["asked"][0]["text"] = json!("the result satisfies the postcondition");
    assert!(work(&label.to_string()).is_err());
}

#[test]
fn full_box_proofs_require_named_terms_for_every_positive_answer() {
    let verdicts: Value = serde_json::from_str(include_str!("../../box-antt/tests/reports/pair.json")).unwrap();
    let digest = "a".repeat(64);
    let claims: Vec<_> = ["safe", "post"]
        .map(|kind| {
            json!({"theorem":format!("boxproof.checked_{kind}_pair"),
        "type":format!("boxproof.Goals.Goal_{kind}_pair"),"verdict":"proved"})
        })
        .into();
    let check = json!({"format":"box-antt-1","version":"0.1.0","selection":"named Blood definitions","sources":{"words.blood":digest,"package.blood":digest},
        "definitions":{"words.pair":{"binding":digest,"project":"words.pair","claims":claims}},
        "blood":{"version":"blood 0.0.25","head":digest,"bindings":digest,"roots":digest,"compiler_sha256":digest},
        "checker":{"kernels":["new","proved"],"image_layer":"sha256:3dd03629a8f8903a0cfb1ab12579dc3ad9ed61d02e6adc1a16690d1c9fa6e80f",
            "binaries":["61008ed2c260628a2a73fdce1643d9cdcaeb02d94f9e0acd66c128da80c577f8","388fc89b22a125f72d275cb5bb737d1a2d8ff206ea02c2fe69ac8119aa8a3be7"]},
        "verdicts":verdicts});
    let text = check.to_string();
    assert!(compare(&text, &text).unwrap().passed);
    let mut newer = check.clone();
    newer["blood"]["version"] = json!("blood 0.0.26 (x86_64-linux)");
    assert_eq!(work(&newer.to_string()).unwrap()["items"], json!([]));
    assert!(compare(&text, &newer.to_string()).is_err());
    newer["blood"]["version"] = json!("blood 0.0.260");
    assert!(work(&newer.to_string()).is_err());
    // Only the exact longer question is known, for a caller of functions with contracts.
    let question = "/verdicts/functions/0/asked/0/text";
    let short = check.pointer(question).unwrap().as_str().unwrap();
    for (more, known) in [(", and meet the contract of each called function", true), (", and more", false)] {
        let mut longer = check.clone();
        *longer.pointer_mut(question).unwrap() = json!(format!("{short}{more}"));
        assert_eq!(work(&longer.to_string()).is_ok(), known);
    }
    for key in [
        "/definitions/words.pair/claims/1/theorem",
        "/definitions/words.pair/claims/0/type",
        "/checker/kernels/1",
        "/blood/version",
        "/selection",
        "/verdicts/functions/0/asked/0/text",
        "/verdicts/functions/0/asked/1/text",
    ] {
        let mut bad = check.clone();
        *bad.pointer_mut(key).unwrap() = json!("stale");
        assert!(work(&bad.to_string()).is_err());
        assert!(compare(&bad.to_string(), &text).is_err());
    }
}
