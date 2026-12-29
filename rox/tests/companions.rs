//! A portable verdict report is enough to triage a problem. When a tool
//! supplies its native report too, insist the two tell the same story.
use rox::{compare::compare, work::work};
use serde_json::{Value, json};

// Captured with Lox 0.1.0, FTLC 0.4.24 and the two kernels on Apple silicon.
// The implementation changed from returning 100 to 99, keeping the same rule.
const GOOD: &str = include_str!("lox/before.json");
const BAD: &str = include_str!("lox/after.json");
const PAGES: &str = include_str!("../../box/tests/samples/pages/check.json");

#[test]
fn limit_refuted_at_101_then_restored() {
    assert_eq!(work(GOOD).unwrap()["items"], json!([]));
    let bad: Value = serde_json::from_str(BAD).unwrap();
    let list = work(BAD).unwrap();
    assert_eq!(list["tool"], "lox");
    assert_eq!(list["items"][0]["function"], "limit");
    assert_eq!(list["items"][0]["source"]["sha256"], bad["source"]);
    assert!(list["items"][0]["why"][0]["message"].as_str().unwrap().contains("101"));
    let lost = compare(GOOD, BAD).unwrap();
    assert_eq!((lost.passed, lost.lost), (false, 2));
    assert_eq!(compare(BAD, GOOD).unwrap_err(), "The baseline has no proved function or claim.");
    assert!(compare(GOOD, GOOD).unwrap().passed);
    assert!(compare(GOOD, &bad["verdicts"].to_string()).is_err());
}

#[test]
fn lox_requires_the_actual_selection_compiler_and_kernel_identities() {
    let original: Value = serde_json::from_str(GOOD).unwrap();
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
    assert!(compare(GOOD, &other.to_string()).is_err());
    other = original;
    other["functions"][0]["rule"]["digest"] = json!("f".repeat(64));
    let comparison = compare(GOOD, &other.to_string()).unwrap();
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
    // Only the exact longer question is known, for a caller of functions with contracts.
    let question = "/verdicts/functions/0/asked/0/text";
    let short = check.pointer(question).unwrap().as_str().unwrap();
    for (more, known) in [(", and meet the contract of each called function", true), (", and more", false)] {
        let mut longer = check.clone();
        *longer.pointer_mut(question).unwrap() = json!(format!("{short}{more}"));
        assert_eq!(work(&longer.to_string()).is_ok(), known);
    }
    // With a loop, no claim says that the function returns. The two forms never mix.
    let clause = "/verdicts/functions/0/asked/1/text";
    let plain = check.pointer(clause).unwrap().as_str().unwrap();
    let turns = short.replace(" trap,", " trap at any turn of a loop or depth of a call,");
    let partial = format!("{} whenever it returns", plain.strip_prefix("returns and ").unwrap());
    for (first, second, known) in [(turns.as_str(), partial.as_str(), true), (&turns, plain, false), (short, &partial, false)] {
        let mut looped = check.clone();
        *looped.pointer_mut(question).unwrap() = json!(first);
        *looped.pointer_mut(clause).unwrap() = json!(second);
        assert_eq!(work(&looped.to_string()).is_ok(), known);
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
