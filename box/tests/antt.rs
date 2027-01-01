use std::process::Command;

/// The combined command enables serde_json's insertion-order maps. A
/// consumer must still be able to reconstruct the same sorted identities.
#[test]
#[ignore = "uses Blood, Docker and the pinned AnTT image"]
fn combined_command_uses_sorted_lineage_keys() {
    use blood_box::check::sha256;
    use serde_json::{Value, json};
    use std::fs;

    let tmp = tempfile::tempdir().unwrap();
    let package = tmp.path().join("source");
    let record = tmp.path().join("record");
    fs::create_dir(&package).unwrap();
    fs::write(package.join("package.blood"), r#"Package { name: "records", version: "0.0.1", caps: [] }"#).unwrap();
    fs::write(package.join("step.blood"), "namespace records\npub fn step(x: u8) -> u8 requires x < 255 ensures { r => r > x } { x + 1 }\n").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_box"))
        .args(["antt", "build"])
        .arg(package)
        .args(["--only", "records.step", "--out"])
        .arg(tmp.path().join("evidence"))
        .arg("--record")
        .arg(&record)
        .arg("--json")
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let lineage: Value = serde_json::from_slice(&fs::read(record.join("lineage.json")).unwrap()).unwrap();
    let sorted = |mut value: Value| {
        value.sort_all_objects();
        sha256(&serde_json::to_vec(&value).unwrap())
    };
    assert_eq!(lineage["binding_sha256"], sorted(lineage["basis"].clone()));
    let row = &lineage["functions"][0];
    let post = &row["claims"][1];
    let clause = &row["model"]["clauses"][1];
    let key = json!({"function":"records.step", "source_index":1, "role":"ensures", "index":0, "text":"ensures { r => r > x }"});
    assert_eq!(clause["clause_sha256"], sorted(key));
    let question = json!({"function":"records.step", "given":row["given"], "role":"postcondition", "asked":post["asked"]});
    assert_eq!(post["statement_sha256"], sorted(question));
    let evidence = json!({"binding_sha256":lineage["binding_sha256"], "statement_sha256":post["statement_sha256"], "record":post["record"],"verdict":"proved"});
    assert_eq!(clause["group"]["evidence_sha256"], sorted(evidence));
}

#[test]
fn the_companion_has_its_own_help_and_requires_a_selection() {
    let run = |args: &[&str]| Command::new(env!("CARGO_BIN_EXE_box")).arg("antt").args(args).output().unwrap();
    let help = run(&["--help"]);
    assert!(help.status.success());
    let text = String::from_utf8(help.stdout).unwrap();
    assert!(text.contains("--only") && text.contains("--lox") && text.contains("verify"));
    assert_eq!(run(&["check"]).status.code(), Some(2));
    assert_eq!(run(&["build", ".", "--only", "pair"]).status.code(), Some(2));
    assert_eq!(run(&["verify", ".", "--only", "pair"]).status.code(), Some(2));
}

#[test]
fn antt_honours_box_blood_and_does_not_return_a_proof_if_the_compiler_is_missing() {
    let result = Command::new(env!("CARGO_BIN_EXE_box"))
        .args(["antt", "check", "../box-antt/examples/words", "--only", "pair", "--json"])
        .env("BLOOD", "/this-path-must-not-be-selected")
        .env("BOX_BLOOD", "missing-box-test-compiler")
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(2));
    assert!(result.stdout.is_empty());
    assert!(String::from_utf8_lossy(&result.stderr).contains("missing-box-test-compiler"));
}

#[test]
fn setup_check_and_antt_fall_back_to_the_same_compiler() {
    for args in
        [&["setup"][..], &["check", "../box-antt/examples/words", "--json"], &["antt", "check", "../box-antt/examples/words", "--only", "pair", "--json"]]
    {
        let result = Command::new(env!("CARGO_BIN_EXE_box")).args(args).env("BOX_BLOOD", "").env("BLOOD", "missing-fallback-compiler").output().unwrap();
        assert_eq!(result.status.code(), Some(2));
        let output = format!("{}{}", String::from_utf8_lossy(&result.stdout), String::from_utf8_lossy(&result.stderr));
        assert!(output.contains("missing-fallback-compiler"), "{args:?}: {output}");
    }
}
