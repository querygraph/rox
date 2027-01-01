//! Keep source review independent of Blood. The optional second inventory
//! must catch omissions in either direction, even after a successful check.

use blood_box::blood::{Blood, Said, Silent};
use blood_box::check;
use serde_json::{Value, json};
use std::cell::Cell;
use std::fs;
use std::path::Path;
use std::process::Command;

const SOURCE: &str = r#"namespace marks
// An earlier multibyte character tests the byte offsets. π
priv fn quote(c: u8) -> bool { c == '\"' || c == '\'' || c == '\\' || c == '\n' || c == '"' }
pub fn after(x: u8) -> u8
    requires x > 0
    ensures { r => r == x }
{ x }
"#;

fn package(source: &str) -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    let save = |name: &str, text: &str| fs::write(folder.path().join(name), text).unwrap();
    save("package.blood", "Package {\n    name: \"marks\"\n    version: \"0.1.0\"\n    caps: []\n}\n");
    save("marks.blood", source);
    save("marks_tests.blood", "namespace marks\nfn ignored() -> u8 { 0 }\n");
    folder
}

fn row(name: &str) -> Value {
    json!({"kind":"fn","file":"./marks.blood","name":format!("marks.{name}")})
}

struct Answers<'a> {
    map: Value,
    change: Option<&'a Path>,
    versions: Cell<usize>,
    switch: bool,
    refuse: bool,
}

impl Answers<'_> {
    fn new(map: Value) -> Self {
        Self { map, change: None, versions: Cell::new(0), switch: false, refuse: false }
    }
}

impl Blood for Answers<'_> {
    fn ask(&self, words: &[&str], _: u64) -> Result<Said, Silent> {
        let hash = "0".repeat(64);
        let out = match words {
            ["--version"] => {
                let n = self.versions.get();
                self.versions.set(n + 1);
                if self.switch && n > 0 { "blood 0.0.28" } else { "blood 0.0.29" }.to_owned()
            }
            ["--db", _, "--json", "check", "."] => {
                json!({"ok":!self.refuse,"stage":"check","head":hash,"evaluated":hash,"bindings":hash,"roots":hash}).to_string()
            }
            ["--db", _, "--json", "map", ".", "--kind=fn", "--names", "--all"] => {
                assert!(!self.refuse);
                if let Some(file) = self.change {
                    fs::write(file, "namespace marks\n").unwrap();
                }
                self.map.to_string()
            }
            _ => panic!("unexpected arguments {words:?}"),
        };
        Ok(Said { out, ..Said::default() })
    }
}

fn compare(source: &str, answers: Answers<'_>, status: u8) -> Value {
    let folder = package(source);
    let mut inventory = check::inventory(folder.path(), None, false).unwrap();
    let original = inventory.report();
    assert!(original.get("reconciliation").is_none());
    inventory.reconcile(folder.path(), &answers).unwrap();
    assert_eq!(inventory.status(), status);
    let mut report = inventory.report();
    let comparison = report.as_object_mut().unwrap().remove("reconciliation").unwrap();
    assert_eq!(original, report);
    assert_eq!(comparison["complete"], status == 0);
    comparison
}

#[test]
fn declarations_are_compared_by_file_and_qualified_name() {
    let answers = Answers::new(json!([row("quote"), row("after"),
        {"file":"marks_tests.blood","kind":"fn","name":"marks.ignored"},
        {"file":"../marks.blood","kind":"fn","name":"marks.quote"},
        {"file":"std/list.blood","kind":"fn","name":"list.new"}
    ]));
    let r = compare(SOURCE, answers, 0);
    assert_eq!(r["matched"], 2);
    assert_eq!(r["compiler_count"], 2);
    assert_eq!(r["compiler"]["version"], "blood 0.0.29");
    let d = &r["declarations"][0];
    assert_eq!(d["qualified"], "marks.after");
    assert_eq!(d["line"], 4);
    assert_eq!(d["status"], "matched");
    assert_eq!(d["clauses"][0]["kind"], "requires");
    let post = &d["clauses"][1];
    assert_eq!(post["kind"], "ensures");
    assert_eq!(post["line"], 6);
    assert_eq!(post["index"], 1);
    let range = post["start_byte"].as_u64().unwrap() as usize..post["end_byte"].as_u64().unwrap() as usize;
    assert_eq!(SOURCE[range].trim(), post["text"].as_str().unwrap());
}

#[test]
fn equal_counts_cannot_hide_missing_functions_or_duplicate_matches() {
    let r = compare(SOURCE, Answers::new(json!([row("quote"), row("lost")])), 2);
    assert_eq!(r["matched"], 1);
    let rows = r["declarations"].as_array().unwrap();
    assert_eq!(rows[0]["status"], "missing_from_compiler");
    assert_eq!(rows[1]["status"], "missing_from_box");
    assert_eq!(rows[1]["qualified"], "marks.lost");
    assert!(rows[1]["function"].is_null());
    assert!(rows[..2].iter().all(|r| r["reason"].is_string()));
    let r = compare(SOURCE, Answers::new(json!([row("quote"), row("quote"), row("after")])), 2);
    assert_eq!(r["matched"], 1);
    assert_eq!(r["declarations"][1]["status"], "ambiguous");
    let source = format!("{SOURCE}fn quote() -> u8 {{ 1 }}\n");
    let r = compare(&source, Answers::new(json!([row("quote"), row("after")])), 2);
    assert_eq!(r["declarations"][2]["status"], "ambiguous");
    assert_eq!(r["declarations"][2]["function"], "marks.quote#2");
}

#[test]
fn unsupported_members_and_failed_readers_are_explicit() {
    let source = format!("{SOURCE}impl Heavy for Row {{ fn weight(x: Self) -> u64 {{ 0 }} }}\n");
    let r = compare(&source, Answers::new(json!([row("quote"), row("after")])), 2);
    let member = &r["declarations"][0];
    assert_eq!(member["status"], "unsupported");
    assert!(member["reason"].as_str().unwrap().contains("impl"));
    for answers in [
        Answers::new(json!([row("quote"), row("after"), {"file":"marks.blood"}])),
        Answers { switch: true, ..Answers::new(json!([row("quote"), row("after")])) },
        Answers { refuse: true, ..Answers::new(json!([])) },
    ] {
        let r = compare(SOURCE, answers, 2);
        assert_eq!(r["matched"], 0);
        assert!(r["compiler_count"].is_null() && r["problem"].is_string());
        assert!(r["declarations"].as_array().unwrap().iter().all(|d| d["status"] == "not_checked" && d["reason"].is_string()));
    }
}

#[test]
fn a_changed_lock_invalidates_the_whole_comparison() {
    let folder = package(SOURCE);
    let file = folder.path().join("package.lock");
    fs::write(&file, "Lock { deps: [] }").unwrap();
    let mut inventory = check::inventory(folder.path(), None, false).unwrap();
    let map = json!([row("quote"), row("after")]);
    inventory.reconcile(folder.path(), &Answers::new(map.clone())).unwrap();
    let lock = check::sha256(&fs::read(&file).unwrap());
    assert_eq!(inventory.report()["reconciliation"]["compiler"]["package_lock_sha256"], lock);
    assert_eq!(inventory.status(), 0);
    let changing = Answers { change: Some(&file), ..Answers::new(map) };
    inventory.reconcile(folder.path(), &changing).unwrap();
    assert_eq!(inventory.status(), 2);
    assert!(inventory.report()["reconciliation"]["problem"].as_str().unwrap().contains("lock changed"));
}

#[test]
fn reconciliation_rejects_changes_to_the_input() {
    let folder = package(SOURCE);
    let mut inventory = check::inventory(folder.path(), None, false).unwrap();
    let file = folder.path().join("marks.blood");
    let changing = Answers { change: Some(&file), ..Answers::new(json!([row("quote"), row("after")])) };
    assert!(inventory.reconcile(folder.path(), &changing).unwrap_err().0.contains("changed"));
    assert!(inventory.reconciliation.is_none());
}

#[test]
fn without_blood_the_cli_still_returns_the_source_inventory() {
    let folder = package(SOURCE);
    let run = |mode: &str, args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_box"))
            .arg(mode)
            .arg(folder.path())
            .arg("--json")
            .args(args)
            .env("BOX_BLOOD", folder.path().join("missing"))
            .output()
            .unwrap()
    };
    let default = run("contracts", &[]);
    assert!(default.status.success());
    let checked = run("contracts", &["--reconcile"]);
    assert_eq!(checked.status.code(), Some(2));
    let report: Value = serde_json::from_slice(&checked.stdout).unwrap();
    assert_eq!(report["functions"], serde_json::from_slice::<Value>(&default.stdout).unwrap()["functions"]);
    assert_eq!(report["proof"], false);
    assert_eq!(report["reconciliation"]["complete"], false);
    assert_eq!(report["reconciliation"]["declarations"][0]["status"], "not_checked");
    assert_eq!(run("check", &["--reconcile"]).status.code(), Some(2));
}

#[test]
#[ignore = "needs a real Blood compiler"]
fn live_map_includes_private_and_following_functions() {
    let folder = package(SOURCE);
    let result = Command::new(env!("CARGO_BIN_EXE_box")).arg("contracts").arg(folder.path()).args(["--json", "--reconcile"]).output().unwrap();
    assert!(result.status.success(), "{}\n{}", String::from_utf8_lossy(&result.stdout), String::from_utf8_lossy(&result.stderr));
    let report: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(report["reconciliation"]["matched"], 2);
    assert_eq!(report["reconciliation"]["declarations"][0]["clauses"][1]["text"], "ensures { r => r == x }");
    assert_eq!(report["reconciliation"]["declarations"][1]["function"], "marks.quote");
}
