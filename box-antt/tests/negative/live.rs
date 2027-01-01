//! Compare each individual answer with its expected scope and both kernels.
//! A trap in the VM alone does not warrant a counterexample from Box.
use super::{BOX, blood, execute, read};
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

mod cases;
use cases::CASES;

#[test]
#[ignore = "uses Blood, Docker and the pinned AnTT image"]
fn failing_questions_never_pass() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let package = root.join("alarms");
    fs::create_dir(&package).unwrap();
    for name in ["package.blood", "alarms.blood", "alarms_tests.blood"] {
        fs::copy(Path::new("tests/negative").join(name), package.join(name)).unwrap();
    }

    let output = execute(blood().current_dir(&package).args(["test", "--engine", "vm", "--json"]), 1);
    let vm: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(vm["requested_engine"], "vm");
    assert_eq!(vm["executed"], CASES.len());
    assert_eq!((vm["passed"].as_u64(), vm["failed"].as_u64(), vm["omitted"].as_u64()), (Some(2), Some(9), Some(0)));

    let evidence = root.join("evidence");
    let record = root.join("history");
    let mut build = Command::new(BOX);
    build.arg("build").arg(&package).arg("--out").arg(&evidence).arg("--record").arg(&record).args(["--json", "--timeout", "150"]);
    for (name, ..) in CASES {
        build.arg("--only").arg(format!("alarms.{name}"));
    }
    let output = execute(&mut build, 2);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report, read(evidence.join("report.json")));
    let lineage = read(record.join("lineage.json"));
    let rows = lineage["functions"].as_array().unwrap();
    assert_eq!(rows.len(), CASES.len());
    let row = |name: &str| rows.iter().find(|r| r["function"] == format!("alarms.{name}")).unwrap();
    let absent = json!({"new":"not_run", "proved":"not_run"});
    let accepted = json!({"new":"accepted", "proved":"accepted"});
    for &(name, expected, answers, detail) in CASES {
        let test = vm["choices"].as_array().unwrap().iter().find(|r| r["name"] == format!("alarms.case {name}")).unwrap();
        assert_eq!(test["observation"]["stop"], if detail.is_empty() { "Complete" } else { "Failed" }, "{test}");
        assert_eq!(test["observation"]["detail"], detail, "{test}");
        let f = row(name);
        assert_eq!(f["verdict"], expected, "{f}");
        assert_eq!(expected == "proved", detail.is_empty(), "{name}");
        if !detail.is_empty() {
            assert!(f["why"][0]["message"].as_str().is_some_and(|s| !s.is_empty()), "{f}");
        }
        let claims = f["claims"].as_array().unwrap();
        assert_eq!(claims.len(), answers.len(), "{f}");
        if claims.is_empty() {
            assert_eq!(f["kernels_if_no_claims"], absent, "{f}");
        }
        for (claim, &answer) in claims.iter().zip(answers) {
            assert_eq!(claim["verdict"], answer, "{f}");
            assert_eq!(&claim["kernels"], if answer == "open" { &absent } else { &accepted }, "{f}");
        }
    }
    assert_eq!(row("impossible")["why"][0]["message"], "the precondition admits no input");
    let clauses = |name: &str| row(name)["model"]["clauses"].as_array().unwrap();
    assert_eq!(clauses("impossible")[1]["status"], "not_checked");
    assert_eq!(clauses("discarded")[0]["status"], "unresolved");
    assert!(clauses("discarded")[0]["reason"].is_string());
    assert_eq!(clauses("second")[0]["status"], "held_at_witness");
    assert_eq!(clauses("second")[1]["status"], "false_at_witness");
    assert_eq!(clauses("second")[0]["group"], clauses("second")[1]["group"]);
    assert_eq!(clauses("second")[1]["group"]["evidence_sha256"], row("second")["claims"][1]["evidence_sha256"]);
    let timing = read(record.join("timing.json"));
    let spans = timing["spans"].as_array().unwrap();
    let operations = |name: &str| spans.iter().find(|r| r["function"] == format!("alarms.{name}")).unwrap()["operations"].as_array().unwrap();
    assert_eq!(operations("impossible").len(), 1);
    assert_eq!(operations("impossible")[0]["status"], "error");
    assert!(!operations("reply").iter().any(|o| o["phase"] == "kernel_replay"));
    assert_eq!(operations("second").last().unwrap()["goals"], json!(["safe_second", "counter_post_second"]));
    assert_eq!(row("second")["claims"][1]["role"], "postcondition");
    assert!(row("second")["why"][0]["message"].as_str().unwrap().ends_with("ensures { r => r != n }"));
    // The test inputs of all five concrete refutations are fixed to the witnesses.
    for (name, inputs) in [
        ("earlier", json!({"n":"255", "x":".None"})),
        ("discarded", json!({"n":"32"})),
        ("doubled", json!({"n":"4611686018427387904"})),
        ("index", json!({"a.len()":"0", "i":"0"})),
        ("second", json!({"n":"0"})),
    ] {
        for claim in row(name)["claims"].as_array().unwrap().iter().filter(|c| c["verdict"] == "refuted") {
            assert_eq!(claim["record"]["counterexample"], inputs, "{claim}");
        }
    }
}
