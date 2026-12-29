//! Later Box and Rat revisions are needed for these two cases. Keep
//! them separate from the original joint suite and its pinned tools.
#[path = "unirox/live.rs"]
mod live;

use live::{Project, files};
use serde_json::json;
use std::fs;

const EXAMPLE: &str = "tests/unirox/conditional";
const SOURCE: &str = "words/words.blood";

#[test]
#[ignore = "needs Rat and Box with postcondition-if-returns, Blood and both AnTT kernels"]
fn weaker_proved_clause_still_fails_review() {
    let p = Project::new(EXAMPLE);
    let original = files(&p.root);
    let good = p.request("check", false, 0);
    let rule = &good["statements"][0];
    // Simulate the reviewer's export in a parent directory. The proposed
    // project and overlay have no authority to replace this baseline.
    let baseline = json!({"format":"approved-rules-1", "tool":"unirox", "rules":[{
        "file":"project/rox.toml", "function":"after_post", "digest":rule["digest"], "contract":rule["contract"]
    }]});
    let path = p.dir.join("review.json");
    fs::write(&path, baseline.to_string()).unwrap();
    let saved = files(&p.dir.join("proofs"));
    let full = ["replay", "project", "--out", "proofs", "--require-reviewed", "review.json", "--json"];
    assert_eq!(p.command(&p.rox, &full, 0)["review"]["approved"], 1);
    p.overlay(SOURCE, |s| s.replace("r > n", "r >= n"));
    for op in ["check", "replay"] {
        let trial = [op, "project", "--overlay", "edited", "--out", "proposal", "--require-reviewed", "review.json", "--json"];
        let result = p.command(&p.rox, &trial, 1);
        assert_eq!(result["run"]["exit"], 0);
        assert_eq!(result["coverage"]["proved"], 1);
        assert_eq!(result["review"]["claims"][0]["standing"], "changed");
        assert_eq!(result["review"]["passed"], false);
        assert_eq!(result["exit"], 1);
    }
    assert_eq!(p.command(&p.rox, &full, 0)["review"]["approved"], 1);
    assert_eq!(fs::read_to_string(path).unwrap(), baseline.to_string());
    assert_eq!(files(&p.dir.join("proofs")), saved);
    assert_eq!(files(&p.root), original);
}

#[test]
#[ignore = "needs Rat and Box with postcondition-if-returns, Blood and both AnTT kernels"]
fn returned_value() {
    let p = Project::new(EXAMPLE);
    let original = files(&p.root);
    let good = p.request("check", false, 0);
    let row = &good["evidence"]["claims"][0];
    assert_eq!(row["kind"], "postcondition-if-returns");
    assert_eq!(row["theorem"], "boxproof.checked_returned_after");
    assert_eq!(good["coverage"]["proved"], 1);
    eprintln!("tools {}", good["evidence"]["tools"]);
    assert_eq!(p.request("replay", false, 0)["evidence"], good["evidence"]);

    p.overlay(SOURCE, |s| s.replace("r > n", "r != 10"));
    p.stale(SOURCE);
    let bad = p.request("check", true, 1);
    let witness = &bad["evidence"]["claims"][0]["witness"];
    assert_eq!(witness["inputs"], json!({"n":"9"}));
    assert_eq!(witness["returned"], json!({"result":"10"}));
    assert!(witness["results"].is_null() && witness["traps"].is_null());
    assert_ne!(bad["statements"][0]["digest"], good["statements"][0]["digest"]);
    let reason = bad["verdicts"]["functions"][0]["why"][0]["message"].as_str().unwrap();
    assert!(reason.contains("at (n = 9). Box computed result = 10."), "{reason}");
    assert_eq!(p.request("replay", true, 1)["verdicts"], bad["verdicts"]);
    p.compare(&good, &bad, "after_post");
    assert_eq!(p.request("prove", false, 0)["verdicts"], good["verdicts"]);
    assert_eq!(p.request("replay", false, 0)["evidence"], good["evidence"]);
    assert_eq!(files(&p.root), original);
}

#[test]
#[ignore = "needs Rat and Box with loops and recursion, Blood and both AnTT kernels"]
fn traps_loops_and_recursion() {
    let p = Project::new(EXAMPLE);
    let source = p.root.join(SOURCE);
    let extra = r#"
pub fn down(n: u32) -> u32
    ensures { r => r == 0 }
{
    let i = n
    while i > 0 { i -= 1 }
    i
}

pub fn digit(n: u8) -> u8
    ensures { r => r < 10 && r <= n }
{
    if n < 10 { return n }
    digit(n - 10)
}
"#;
    fs::write(&source, fs::read_to_string(&source).unwrap() + extra).unwrap();
    let path = p.root.join("rox.toml");
    let mut manifest = fs::read_to_string(&path).unwrap();
    for name in ["down", "digit"] {
        manifest.push_str(&format!("\n[[unit]]\nname = '{name}'\nengine = 'box'\nsource = '{SOURCE}'\nsymbol = 'words.{name}'\n"));
    }
    for (unit, name, kind) in [
        ("after", "after_total", "postcondition"),
        ("down", "down_total", "postcondition"),
        ("down", "down_post", "postcondition-if-returns"),
        ("digit", "digit_post", "postcondition-if-returns"),
    ] {
        manifest.push_str(&format!("\n[[claim]]\nname = '{name}'\nowner = 'box'\nkind = '{kind}'\nunits = ['{unit}']\n"));
    }
    fs::write(path, manifest).unwrap();
    let original = files(&p.root);
    let report = p.request("check", false, 2);
    assert_eq!(report["format"], "rox-claims-1", "{report}");
    let rows = report["evidence"]["claims"].as_array().unwrap();
    assert_eq!(rows.iter().map(|r| r["verdict"].as_str().unwrap()).collect::<Vec<_>>(), ["proved", "refuted", "unknown", "proved", "proved"]);
    assert_eq!(rows[1]["witness"]["inputs"], json!({"n":"4294967295"}));
    assert!(rows[1]["witness"]["returned"].is_null());
    assert!(rows[2]["why"].to_string().contains("postcondition-if-returns"));
    assert!(report["statements"][2]["digest"].is_null());
    for i in [3, 4] {
        let given = &rows[i]["given"];
        assert!(given.to_string().contains("rule of Box"), "{given}");
        assert_eq!(report["statements"][i]["contract"]["given"], *given);
    }
    assert!(rows[4]["given"].to_string().contains("stack"));
    assert_eq!(p.request("replay", false, 2)["evidence"], report["evidence"]);
    assert_eq!(files(&p.root), original);
}
