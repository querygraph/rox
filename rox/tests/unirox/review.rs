use serde_json::{Value, json};
use std::{fs, path::Path};

/// Decisions are made up here to exercise the CLI reader. Only an explicit
/// editor action writes a real approval. No proof ever creates one.
pub(super) fn exercise(project: &Path, good: &Value, invoke: &impl Fn(&[&str], &str, i32) -> Value) {
    let approved = project.join("review.json");
    let statements = good["statements"].as_array().unwrap();
    let rules: Vec<_> = statements
        .iter()
        .map(|s| {
            json!({"file":"rox.toml","function":s["name"],
        "digest":s["digest"],"contract":s["contract"]})
        })
        .collect();
    let write = |rules: &[Value]| fs::write(&approved, json!({"format":"approved-rules-1","tool":"unirox","rules":rules}).to_string()).unwrap();
    let required = ["check", ".", "--require-reviewed", "review.json", "--json"];
    let compared = ["check", ".", "--approved=review.json", "--json"];
    write(&rules[..3]);
    let pending = invoke(&required, "", 1);
    assert_eq!(pending["run"]["exit"], 0);
    assert_eq!(pending["verdicts"], good["verdicts"]);
    assert_eq!(pending["review"]["approved"], 3);
    assert_eq!(pending["review"]["claims"][3]["standing"], "missing");
    let compatible = invoke(&compared, "", 0);
    assert_eq!(compatible["review"]["complete"], false);
    assert_eq!(compatible["review"]["passed"], true);
    assert!(rox::compare::compare(&pending.to_string(), &compatible.to_string()).unwrap().passed);
    let work = rox::work::work(&pending.to_string()).unwrap();
    assert_eq!(work["scope"]["review"]["passed"], false);
    assert_eq!(work["items"], json!([]));
    let mut fake = pending.clone();
    fake["review"]["approved"] = json!(4);
    assert!(rox::work::work(&fake.to_string()).is_err());

    write(&rules);
    let all = invoke(&required, "", 0);
    assert_eq!(all["review"]["complete"], true);
    assert_eq!(invoke(&["replay", ".", "--require-reviewed=review.json", "--json"], "", 0)["review"], all["review"]);
    let subset = invoke(&["prove", ".", "--claim", "pair_safe", "--require-reviewed", "review.json", "--json"], "", 0);
    assert_eq!(subset["review"]["approved"], 1);
    assert_eq!(subset["review"]["requested"], 1);
    assert_eq!(subset["review"]["declared"], 4);
    assert_eq!(subset["review"]["claims"][1]["standing"], "not checked");
    for change in ["weaker", "assumption", "target"] {
        let changed = invoke(&compared, change, 1);
        assert_eq!(changed["coverage"]["proved"], 4);
        assert_eq!(changed["review"]["claims"][3]["standing"], "changed");
    }
    // Box carries the C++ input domain in given. The statement can read
    // identically and still promise agreement on fewer inputs.
    let restricted = invoke(&required, "cpp-domain", 1);
    assert_eq!(restricted["run"]["exit"], 0);
    assert_eq!(restricted["coverage"]["proved"], 4);
    assert_eq!(restricted["review"]["approved"], 3);
    assert_eq!(restricted["review"]["claims"][3]["standing"], "changed");
    let mut expected = rules[3]["contract"].clone();
    expected["given"].as_array_mut().unwrap().push(json!("C++: row < 100"));
    assert_eq!(restricted["statements"][3]["contract"], expected);
    assert_ne!(restricted["statements"][3]["digest"], rules[3]["digest"]);
    assert_eq!(invoke(&required, "", 0)["review"], all["review"]);
    let unknown = invoke(&required, "unknown", 2);
    assert_eq!(unknown["review"]["claims"][1]["standing"], "unknown");
    assert!(unknown["statements"][1]["digest"].is_null());
    let broken = invoke(&["check", ".", "--overlay", "../edited", "--require-reviewed", "review.json", "--json"], "", 1);
    assert_eq!(broken["review"]["approved"], 4);
    assert_eq!(broken["coverage"]["refuted"], 1);
    assert_eq!(broken["statements"], good["statements"]);
    assert_eq!(rox::work::work(&broken.to_string()).unwrap()["items"][0]["source"]["statements"], good["statements"]);
    let mut retired = rules.clone();
    retired.push(json!({"file":"rox.toml","function":"retired","digest":"f".repeat(64)}));
    write(&retired);
    assert_eq!(invoke(&compared, "", 1)["review"]["claims"][4]["standing"], "gone");
    for (key, value) in [
        ("file", json!("../rox.toml")),
        ("function", json!("pair_post")),
        ("digest", json!("abc")),
        ("elsewhere", json!(true)),
        ("contract", json!({"name":"pair_checks","statement":"different"})),
    ] {
        let mut malformed = rules.clone();
        malformed[0][key] = value;
        write(&malformed);
        assert_eq!(invoke(&required, "", 2)["format"], "rox-claims-error-1");
    }
    write(&[rules[0].clone(), rules[0].clone()]);
    invoke(&required, "", 2);
    fs::write(&approved, r#"{"format":"approved-rules-1","tool":"rox","rules":[]}"#).unwrap();
    invoke(&required, "", 2);
    fs::remove_file(&approved).unwrap();
    invoke(&["check", ".", "--json"], "", 0);
}
