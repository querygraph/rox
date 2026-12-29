//! `box claims` on the example of Blood and C++, with the real tools.
//! Set BOX_BLOOD (or BLOOD), LOX and FTLC. The pinned AnTT image must be loaded.
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

const EXAMPLES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../box-antt/examples");

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_file() {
            fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
        }
    }
}

fn project(root: &Path) -> PathBuf {
    let project = root.join("project");
    for name in ["words", "bridge"] {
        copy(&Path::new(EXAMPLES).join(name), &project.join(name));
    }
    fs::copy(Path::new(EXAMPLES).join("rox.toml"), project.join("rox.toml")).unwrap();
    project
}

fn edit(path: &Path, from: &str, to: &str) {
    let text = fs::read_to_string(path).unwrap();
    assert!(text.contains(from));
    fs::write(path, text.replace(from, to)).unwrap();
}

/// Lox's model, named as Rat names it: by the path in the project.
fn model(project: &Path, out: &Path) {
    let lox = env::var_os("LOX").unwrap_or_else(|| "lox".into());
    let run = Command::new(lox).arg("model").arg(project.join("bridge/under.cpp")).args(["--only", "FK::under", "--out"]).arg(out).output().unwrap();
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    let path = out.join("report.json");
    // Lox names the file by its whole path here and in its diagnostics. Its answer to Rat names it from the project.
    let text = fs::read_to_string(&path).unwrap().replace(&format!("{}/", project.canonicalize().unwrap().display()), "");
    let mut report: Value = serde_json::from_str(&text).unwrap();
    report["units"][0]["source"] = json!("bridge/under.cpp");
    fs::write(path, report.to_string()).unwrap();
}

struct Answer {
    exit: Option<i32>,
    line: Value,
    result: Value,
    said: String,
}

fn claims(project: &Path, lox: &Path, out: &Path, saved: Option<&Path>) -> Answer {
    selected(project, lox, out, saved, &[])
}

/// Only the claims with these names, or all without any.
fn selected(project: &Path, lox: &Path, out: &Path, saved: Option<&Path>, only: &[&str]) -> Answer {
    let claim = |name: &str, kind: &str| json!({"name": name, "kind": kind, "units": ["pair"]});
    let mut request = json!({
        "format": "engine-request-1", "engine": "box", "operation": "check", "root": project,
        "target": format!("{}-{}", env::consts::ARCH, env::consts::OS),
        "units": [
            {"name": "pair", "source": "words/words.blood", "symbol": "words.pair"},
            {"name": "under", "source": "bridge/under.cpp", "symbol": "FK::under"},
        ],
        "claims": [
            claim("pair_checks", "checks"), claim("pair_safe", "safety"), claim("pair_post", "postcondition"),
            {"name": "pair_is_under", "kind": "equality", "units": ["pair", "under"], "spec": "bridge/Spec.antt", "proof": "bridge/Proof.antt"},
        ],
        "supplied": [{"unit": "under", "engine": "lox", "report": lox.join("report.json"), "files": [lox.join("src/Code.antt"), lox.join("src/Word.antt")]}],
    });
    if !only.is_empty() {
        request["claims"].as_array_mut().unwrap().retain(|claim| only.contains(&claim["name"].as_str().unwrap()));
    }
    if let Some(saved) = saved {
        request["operation"] = json!("replay");
        request["saved"] = json!(saved);
    }
    let file = out.with_extension("json");
    fs::write(&file, request.to_string()).unwrap();
    let run = Command::new(env!("CARGO_BIN_EXE_box")).arg("claims").arg(&file).arg("--out").arg(out).output().unwrap();
    let result = fs::read(out.join("result.json")).ok().map_or(Value::Null, |text| serde_json::from_slice(&text).unwrap());
    Answer {
        exit: run.status.code(),
        line: serde_json::from_slice(&run.stdout).unwrap_or(Value::Null),
        result,
        said: String::from_utf8_lossy(&run.stderr).into_owned(),
    }
}

fn verdicts(answer: &Answer) -> Vec<(&str, &str)> {
    let rows = answer.result["claims"].as_array().unwrap_or_else(|| panic!("no result: {}", answer.said));
    rows.iter().map(|c| (c["name"].as_str().unwrap(), c["verdict"].as_str().unwrap())).collect()
}

fn files(root: &Path, dir: &Path, all: &mut BTreeMap<PathBuf, Vec<u8>>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files(root, &path, all);
        } else {
            all.insert(path.strip_prefix(root).unwrap().into(), fs::read(&path).unwrap());
        }
    }
}

fn contents(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut all = BTreeMap::new();
    files(root, root, &mut all);
    all
}

#[test]
#[ignore = "uses Blood, Lox, FTLC, Docker and the pinned AnTT image"]
fn a_change_in_one_language_breaks_only_the_shared_claim() {
    let tmp = tempfile::tempdir().unwrap();
    let at = |name: &str| tmp.path().join(name);
    let project = project(tmp.path());
    let before = contents(&project);
    model(&project, &at("lox"));

    let good = claims(&project, &at("lox"), &at("good"), None);
    let all = |last| vec![("pair_checks", "proved"), ("pair_safe", "proved"), ("pair_post", "proved"), ("pair_is_under", last)];
    assert_eq!(verdicts(&good), all("proved"));
    assert_eq!((good.exit, good.line["exit"].as_i64()), (Some(0), Some(0)), "{}", good.said);
    assert_eq!(contents(&project), before, "a run must leave the project alone");

    // The same project elsewhere gives the same bytes, so none of them can name a folder of this machine.
    let elsewhere = at("elsewhere/project");
    for name in ["words", "bridge"] {
        copy(&project.join(name), &elsewhere.join(name));
    }
    let again = claims(&elsewhere, &at("lox"), &at("again"), None);
    assert_eq!(again.exit, Some(0));
    let saved = contents(&at("good"));
    assert_eq!(saved, contents(&at("again")));
    for (name, text) in &saved {
        assert!(!String::from_utf8_lossy(text).contains(tmp.path().to_str().unwrap()), "{} has an absolute path", name.display());
    }
    assert_eq!(claims(&project, &at("lox"), &at("replayed"), Some(&at("good"))).exit, Some(0));

    // Only the C++ changes. The old evidence is stale, and a new check shows an input.
    edit(&project.join("bridge/under.cpp"), "<< 32", "<< 31");
    model(&project, &at("lox31"));
    let stale = claims(&project, &at("lox31"), &at("stale"), Some(&at("good")));
    assert_eq!(stale.exit, Some(2));
    assert!(stale.line["changed"].as_array().is_some_and(|l| !l.is_empty()), "{} {}", stale.line, stale.said);
    let bad = claims(&project, &at("lox31"), &at("bad"), None);
    assert_eq!(verdicts(&bad), all("refuted"));
    assert_eq!(bad.exit, Some(1));
    let witness = &bad.result["claims"][3]["witness"];
    assert_eq!(witness["inputs"], json!({"a": "1", "b": "0"}));
    assert_eq!(witness["results"], json!({"pair": "4294967296", "specification": "2147483648"}));
    assert_eq!(witness["checked_by"], json!(["antt-new", "antt-proved"]));
    assert!(witness["traps"].is_null());
    assert_eq!(claims(&project, &at("lox31"), &at("same"), Some(&at("bad"))).exit, Some(1), "a refutation replays too");

    edit(&project.join("bridge/under.cpp"), "<< 31", "<< 32");
    model(&project, &at("lox32"));
    assert_eq!(claims(&project, &at("lox32"), &at("repaired"), Some(&at("good"))).exit, Some(0));
}

/// Found by an outside review of da836e5: the kernels compare values of the model, and a developer reads what a function returns.
#[test]
#[ignore = "uses Blood, Lox, FTLC, Docker and the pinned AnTT image"]
fn an_equality_needs_a_result_that_is_returned() {
    let tmp = tempfile::tempdir().unwrap();
    let at = |name: &str| tmp.path().join(name);
    let project = project(tmp.path());
    model(&project, &at("lox"));
    let only = ["pair_is_under"];
    let ask = |out: &str| selected(&project, &at("lox"), &at(out), None, &only);
    let good = ask("good");
    let claim = &good.result["claims"][0];
    assert_eq!((good.exit, claim["verdict"].as_str()), (Some(0), Some("proved")), "{}", good.said);
    assert_eq!((claim["theorem"].as_str(), claim["returns"].as_str()), (Some("boxproof.checked_exact_pair"), Some("boxproof.checked_safe_pair")));

    // The value of the model stays equal, but Blood traps for a >= 32.
    let blood = project.join("words/words.blood");
    let line = "    (a.to_u64() << 32) | b.to_u64()";
    edit(&blood, line, &format!("    let extra = 1u32 << a;\n{line}"));
    let trap = ask("trap");
    let claim = &trap.result["claims"][0];
    assert_eq!((trap.exit, claim["verdict"].as_str()), (Some(1), Some("refuted")), "{claim}");
    let a: u32 = claim["witness"]["inputs"]["a"].as_str().unwrap().parse().unwrap();
    assert!(a >= 32 && claim["witness"]["results"].is_null() && claim["witness"]["traps"] == true && claim["returns"].is_null(), "{claim}");
    assert_eq!(claim["theorem"], "boxproof.checked_counter_safe_pair");
    assert_eq!(claim["why"].as_array().unwrap().len(), 1, "only the reason of this claim: {claim}");
    edit(&blood, &format!("    let extra = 1u32 << a;\n{line}"), line);
    assert_eq!(selected(&project, &at("lox"), &at("back"), Some(&at("good")), &only).exit, Some(0));

    // The specification calls the C++ function with its arguments exchanged. The other value is the specification's.
    edit(
        &project.join("bridge/Spec.antt"),
        "pair row sub = back64 (Cpp.under (to32 row) (to32 sub))",
        "pair row sub = back64 (Cpp.under (to32 sub) (to32 row))",
    );
    let swapped = ask("swapped");
    let witness = &swapped.result["claims"][0]["witness"];
    assert_eq!(witness["inputs"], json!({"a": "1", "b": "0"}));
    assert_eq!(witness["results"], json!({"pair": "4294967296", "specification": "1"}));

    // Blood alone proves the listed checks, so no kernel is named.
    let checks = selected(&project, &at("lox"), &at("checks"), None, &["pair_checks"]);
    let tools = checks.result["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect::<Vec<_>>();
    assert_eq!((checks.exit, tools), (Some(0), vec!["blood"]));
}

/// A clause for the calls that return. A trap neither proves nor refutes it, and a loop answers no other clause.
#[test]
#[ignore = "uses Blood, Docker and the pinned AnTT image"]
fn a_clause_may_hold_only_if_the_function_returns() {
    let tmp = tempfile::tempdir().unwrap();
    let project = tmp.path().join("project");
    copy(&Path::new(EXAMPLES).join("words"), &project.join("words"));
    fs::write(
        project.join("words/words.blood"),
        "namespace words

/// Traps at the largest number, and keeps its promise elsewhere.
pub fn after(n: u32) -> u32
    ensures { r => r > n }
{
    n + 1
}

/// Traps at the largest number, and breaks its promise at 9.
pub fn wrong(n: u32) -> u32
    ensures { r => r != 10 }
{
    n + 1
}

pub fn down(n: u32) -> u32
    ensures { r => r == 0 }
{
    let i = n
    while i > 0 { i -= 1 }
    i
}
",
    )
    .unwrap();
    let ask = |out: &str, symbol: &str, claims: &[(&str, &str)], saved: Option<&str>| {
        let out = tmp.path().join(out);
        let claims = claims.iter().map(|(name, kind)| json!({"name": name, "kind": kind, "units": ["it"]})).collect::<Vec<_>>();
        let mut request = json!({
            "format": "engine-request-1", "engine": "box", "operation": "check", "root": project,
            "target": format!("{}-{}", env::consts::ARCH, env::consts::OS),
            "units": [{"name": "it", "source": "words/words.blood", "symbol": symbol}],
            "claims": claims, "supplied": [],
        });
        if let Some(saved) = saved {
            request["operation"] = json!("replay");
            request["saved"] = json!(tmp.path().join(saved));
        }
        let file = out.with_extension("json");
        fs::write(&file, request.to_string()).unwrap();
        let run = Command::new(env!("CARGO_BIN_EXE_box")).arg("claims").arg(&file).arg("--out").arg(&out).output().unwrap();
        let result: Value = fs::read(out.join("result.json")).ok().map_or(Value::Null, |text| serde_json::from_slice(&text).unwrap());
        assert!(result["claims"].is_array(), "{}", String::from_utf8_lossy(&run.stderr));
        (run.status.code(), result)
    };
    let both = [("safe", "safety"), ("post", "postcondition"), ("if", "postcondition-if-returns")];

    let (exit, after) = ask("after", "words.after", &both, None);
    let rows = after["claims"].as_array().unwrap();
    assert_eq!(rows.iter().map(|c| c["verdict"].as_str().unwrap()).collect::<Vec<_>>(), ["refuted", "refuted", "proved"], "{after}");
    assert_eq!(exit, Some(1));
    assert_eq!(rows[2]["kind"], "postcondition-if-returns");
    assert_eq!(rows[2]["statement"], "words.after: if the function returns normally, the result satisfies ensures { r => r > n }");
    assert_eq!(rows[2]["theorem"], "boxproof.checked_returned_after");
    assert!(rows[2]["witness"].is_null());

    let (exit, wrong) = ask("wrong", "words.wrong", &both[2..], None);
    let row = &wrong["claims"][0];
    assert_eq!((exit, row["verdict"].as_str()), (Some(1), Some("refuted")), "{wrong}");
    assert_eq!(row["witness"]["inputs"], json!({"n": "9"}));
    assert_eq!(row["witness"]["returned"], json!({"result": "10"}));
    assert_eq!(ask("wrong2", "words.wrong", &both[2..], Some("wrong")).0, Some(1));

    let (exit, down) = ask("down", "words.down", &both, None);
    let rows = down["claims"].as_array().unwrap();
    assert_eq!(rows.iter().map(|c| c["verdict"].as_str().unwrap()).collect::<Vec<_>>(), ["proved", "unknown", "proved"], "{down}");
    assert_eq!(exit, Some(2));
    assert!(rows[1]["why"].to_string().contains("Ask for postcondition-if-returns"));
    assert_eq!(rows[2]["statement"], "words.down: if the function returns normally, the result satisfies ensures { r => r == 0 }");
    for i in [0, 2] {
        assert!(rows[i]["given"].to_string().contains("rule of Box"), "{}", rows[i]["given"]);
    }
}
