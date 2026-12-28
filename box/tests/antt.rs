use std::process::Command;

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
