//! This binary is both the test and, only when its child calls it, the stand-in for Rat.
use rox::rules::sha256;
use serde_json::{Value, json};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

mod conditional;
mod review;
mod single;

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/unirox");
const EXAMPLES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../box-antt/examples");

fn read(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn copy_files(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_file() {
            fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
        }
    }
}

fn stand_in(args: &[String]) -> u8 {
    assert_eq!(args[0], "claims");
    if env::var("ROX_TEST_CASE").as_deref() == Ok("old-rat") {
        eprintln!("error: unrecognized subcommand 'claims'\n\n  tip: a similar subcommand exists: 'clean'");
        return 2;
    }
    let operation = args[1].as_str();
    let project = Path::new(&args[2]);
    assert_eq!(args.last().unwrap(), "--json");
    let option = |key| args.windows(2).find(|p| p[0] == key).map(|p| Path::new(&p[1]));
    let out = option("--out").unwrap();
    let conditional = project.join("words/words.blood").is_file() && !project.join("bridge").is_dir();
    if conditional || project.join("postage/rate.ml").is_file() || project.join("src/lib.rs").is_file() {
        return single::answer(operation, project, option("--overlay"), out);
    }
    let picks: Vec<_> = args.windows(2).filter(|p| p[0] == "--claim").map(|p| p[1].clone()).collect();
    let file = "bridge/under.cpp";
    let source = option("--overlay").map(|p| p.join(file)).filter(|p| p.exists()).unwrap_or_else(|| project.join(file));
    let changed = fs::read_to_string(&source).unwrap().contains("<< 31");
    let data = Path::new(DATA).join(if changed { "changed" } else { "passing" });
    let mut run = read(&data.join("run.json"));
    let mut evidence = read(&data.join("evidence.json"));
    let case = env::var("ROX_TEST_CASE").unwrap_or_default();
    if case != "example" {
        evidence.as_object_mut().unwrap().remove("example");
        evidence["synthetic_test"] = json!(true);
    }
    if !picks.is_empty() {
        for doc in [&mut run, &mut evidence] {
            doc["selection"] = json!(picks);
            doc["claims"].as_array_mut().unwrap().retain(|r| picks.iter().any(|n| r["name"] == *n));
        }
        run["exit"] = json!(u8::from(evidence["claims"].as_array().unwrap().iter().any(|row| row["verdict"] != "proved")));
    }
    if matches!(case.as_str(), "subject" | "other-symbol") {
        let manifest = evidence["inputs"].as_array_mut().unwrap().iter_mut().find(|i| i["path"] == "rox.toml").unwrap();
        manifest["sha256"] = json!(sha256(&fs::read(project.join("rox.toml")).unwrap()));
    }
    if case == "subject" {
        evidence["calls"][0]["units"][0] = json!("renamed");
        evidence["claims"][3]["units"][1] = json!("renamed");
    }
    if case == "other-body" || case == "editor" {
        evidence["inputs"][2]["sha256"] = json!(sha256(&fs::read(&source).unwrap()));
    }
    if case == "editor"
        && let Some(proof) = option("--overlay").map(|dir| dir.join("bridge/Proof.antt")).filter(|path| path.is_file())
    {
        let record = evidence["inputs"].as_array_mut().unwrap().iter_mut().find(|row| row["path"] == "bridge/Proof.antt").unwrap();
        record["sha256"] = json!(sha256(&fs::read(proof).unwrap()));
    }
    if case == "other-flags" {
        evidence["calls"][0]["flags"] = json!(["-include", "other.hpp"]);
    }
    run["operation"] = json!(operation);
    if operation != "check" {
        for step in run["claims"].as_array_mut().unwrap() {
            step["run"] = json!(if operation == "replay" { "replayed" } else { "fresh" });
        }
    }
    let path = out.join("evidence.json");
    if operation == "replay"
        && changed
        && path.is_file()
        && read(&path)["claims"].as_array().unwrap().iter().any(|c| c["name"] == "pair_is_under" && c["verdict"] == "proved")
    {
        let mut stale = read(&Path::new(DATA).join("stale/run.json"));
        if !picks.is_empty() {
            stale["selection"] = json!(picks);
            stale["claims"].as_array_mut().unwrap().retain(|c| picks.iter().any(|name| *name == c["name"]));
        }
        println!("{stale}");
        return 2;
    }
    if matches!(case.as_str(), "supplied" | "bad-supply" | "wrong-supplier") {
        let supplier = if case == "wrong-supplier" { "pair" } else { "under" };
        let path = format!("supplied:{supplier}/Word.antt");
        let hash = if case == "bad-supply" { "0".repeat(64) } else { sha256(&fs::read(data.join("lox/Word.antt")).unwrap()) };
        evidence["inputs"].as_array_mut().unwrap().push(json!({"path":path,"sha256":hash}));
        evidence["claims"][3]["inputs"].as_array_mut().unwrap().push(json!(path));
    }
    let rows = &mut evidence["claims"];
    match case.as_str() {
        "duplicate" => rows[2] = rows[0].clone(),
        "missing" => {
            rows.as_array_mut().unwrap().pop();
        }
        "bad-label" => rows[0]["statement"] = json!("the result satisfies the postcondition"),
        "no-sites" => rows[0]["counts"]["proved"] = json!(0),
        "no-return" => rows[3]["returns"] = Value::Null,
        "wrong-theorem" => rows[3]["theorem"] = json!("boxproof.checked_exact_other"),
        "wrong-return" => rows[3]["returns"] = json!("boxproof.checked_safe_other"),
        "no-kernel" => rows[3]["checkers"] = json!(["antt-new"]),
        "no-witness" => rows[3]["witness"] = Value::Null,
        "equal" => rows[3]["witness"]["results"]["specification"] = json!("4294967296"),
        "noncanonical" => rows[3]["witness"]["results"]["specification"] = json!("04294967296"),
        "trap" => {
            rows[3]["witness"].as_object_mut().unwrap().remove("results");
            rows[3]["witness"]["traps"] = json!(true);
        }
        "ambiguous" => rows[3]["witness"]["traps"] = json!(true),
        "spurious-return" => rows[3]["witness"]["returned"] = json!({"result":"10"}),
        "weaker" => rows[3]["statement"] = json!("result fits in 64 bits"),
        "assumption" => rows[3]["given"] = json!(["a = 0"]),
        "cpp-domain" => rows[3]["given"].as_array_mut().unwrap().push(json!("C++: row < 100")),
        "target" => evidence["calls"][0]["target"] = json!("aarch64-macos"),
        "compiler" => evidence["tools"][4]["sha256"] = json!("a".repeat(64)),
        "reordered" => evidence["tools"].as_array_mut().unwrap().reverse(),
        "wrong-owner" => rows[3]["owner"] = json!("lox"),
        "wrong-tool" => rows[3]["tools"] = json!(["not-recorded"]),
        "bad-digest" => evidence["tools"][4]["sha256"] = json!("bad"),
        "bad-call" => evidence["calls"][0]["units"] = json!(["pair"]),
        "no-model" => {
            evidence["calls"].as_array_mut().unwrap().remove(0);
        }
        "bad-folder" => evidence["inputs"][4]["sha256"] = json!("f".repeat(64)),
        "bad-path" => evidence["inputs"].as_array_mut().unwrap().push(json!({"path":"other:src.rs","absent":true})),
        "new-input" => evidence["inputs"].as_array_mut().unwrap().push(json!({"path":"words/new.antt","absent":true})),
        "toolchain" => evidence["inputs"].as_array_mut().unwrap().push(json!({"path":"toolchain:bin/compiler","sha256":"a".repeat(64)})),
        "out-of-order" => run["selection"].as_array_mut().unwrap().reverse(),
        "unknown" | "unknown-checked" => {
            rows[1]["verdict"] = json!("unknown");
            if case == "unknown" {
                rows[1]["checkers"] = json!([]);
            }
            run["exit"] = json!(2);
        }
        "reused" => run["claims"][0]["run"] = json!("reused"),
        "skipped" => run["claims"][0]["run"] = json!("not_run"),
        _ => (),
    }
    if operation != "replay" {
        for engine in ["lox", "box"] {
            copy_files(&data.join(engine), &out.join(engine));
        }
        let bytes = serde_json::to_vec(&evidence).unwrap();
        fs::write(&path, bytes).unwrap();
    }
    run["evidence"]["sha256"] = json!(sha256(&fs::read(&path).unwrap()));
    if case == "digest" {
        run["evidence"]["sha256"] = json!("0".repeat(64));
    }
    if case == "damage" {
        fs::write(out.join("lox/Word.antt"), "changed").unwrap();
    }
    if case == "stale" {
        fs::write(&source, "changed").unwrap();
    }
    println!("{run}");
    run["exit"].as_u64().unwrap() as u8
}

struct Trial(PathBuf);
impl Drop for Trial {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn main() {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.first().is_some_and(|s| s == "claims") {
        assert!(env::var_os("ROX_TEST_CASE").is_some(), "This process only serves test data.");
        std::process::exit(stand_in(&args).into());
    }
    let tmp = env::temp_dir().join(format!("rox-unirox-{}", std::process::id()));
    fs::create_dir(&tmp).unwrap();
    let _guard = Trial(tmp.clone());
    let project = tmp.join("project");
    for name in ["words", "bridge"] {
        copy_files(&Path::new(EXAMPLES).join(name), &project.join(name));
    }
    fs::copy(Path::new(DATA).join("rox.toml"), project.join("rox.toml")).unwrap();
    let source = project.join("bridge/under.cpp");
    let original = fs::read_to_string(&source).unwrap();
    fs::create_dir_all(tmp.join("edited/bridge")).unwrap();
    fs::write(tmp.join("edited/bridge/under.cpp"), original.replace("<< 32", "<< 31")).unwrap();
    let output = |args: &[&str], case: &str, exit: i32| {
        let rat = if case == "no-rat" { tmp.join("absent-rat") } else { env::current_exe().unwrap() };
        let output = Command::new(env!("CARGO_BIN_EXE_rox"))
            .current_dir(&project)
            .args(args)
            .env("ROX_RAT", rat)
            .env("ROX_TEST_CASE", case)
            .env("XDG_CACHE_HOME", tmp.join("cache"))
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(exit), "{args:?} {case} {}", String::from_utf8_lossy(&output.stderr));
        String::from_utf8(output.stdout).unwrap()
    };
    let invoke = |args: &[&str], case: &str, exit: i32| {
        let text = output(args, case, exit);
        serde_json::from_str::<Value>(&text).unwrap_or_else(|_| panic!("{args:?} {case}: {text}"))
    };
    let check = ["check", ".", "--json"];
    let listed = invoke(&["list-claims", ".", "--json"], "", 0);
    for case in ["no-rat", "old-rat"] {
        let error = invoke(&check, case, 2);
        assert_eq!(error["format"], "rox-claims-error-1");
        assert!(error.get("verdicts").is_none());
        let message = error["message"].as_str().unwrap();
        assert!(message.contains("ROX_RAT") && message.contains("rox.ratExecutable") && message.contains("list-claims"));
        assert!(!message.contains("clean"));
        assert_eq!(invoke(&["list-claims", ".", "--json"], case, 0), listed);
    }
    assert_eq!(listed["claims"][3]["name"], "pair_is_under");
    assert_eq!(listed["units"][1]["symbol"], "FK::under");
    let equality = json!(["pair_is_under"]);
    for source in ["bridge/under.cpp", "bridge/Proof.antt", "bridge/Spec.antt"] {
        let subset = invoke(&["list-claims", ".", "--file", source, "--json"], "", 0);
        assert_eq!(subset["declared"], 4);
        assert_eq!(subset["claims"], json!([listed["claims"][3]]));
        assert_eq!(subset["unit_coverage"]["names"], json!(["pair", "under"]));
    }
    assert_eq!(invoke(&["list-claims", ".", "--file", "words/words.blood", "--json"], "", 0)["claims"], listed["claims"]);
    let by_file = invoke(&["check", ".", "--file", "bridge/under.cpp", "--json"], "", 0);
    assert_eq!(by_file["run"]["selection"], equality);
    assert_eq!(by_file["coverage"]["units"], listed["unit_coverage"]);
    for args in [["replay", ".", "--claim", "pair_is_under", "--json"], ["replay", ".", "--file", "bridge/Proof.antt", "--json"]] {
        assert_eq!(invoke(&args, "", 0)["verdicts"], by_file["verdicts"]);
    }
    let stale = invoke(&["replay", ".", "--file", "bridge/under.cpp", "--overlay", "../edited", "--json"], "", 2);
    assert!(stale["message"].as_str().unwrap().contains("bridge/under.cpp"));
    let broken = invoke(&["coverage", ".", "--file", "bridge/under.cpp", "--overlay", "../edited", "--json"], "", 1);
    assert_eq!(broken["run"]["selection"], equality);
    assert_eq!(broken["coverage"]["proved"], 0);
    assert_eq!(broken["coverage"]["refuted"], 1);
    assert_eq!(broken["coverage"]["requested"], 1);
    assert_eq!(broken["coverage"]["units"]["selected"], 2);
    assert_eq!(rox::work::work(&broken.to_string()).unwrap()["scope"]["coverage"], broken["coverage"]);
    for args in [
        &["check", ".", "--file", "unknown.cpp", "--json"][..],
        &["check", ".", "--file", "../escape", "--json"],
        &["check", ".", "--file", "bridge/under.cpp", "--claim", "pair_safe", "--json"],
    ] {
        assert_eq!(invoke(args, "", 2)["format"], "rox-claims-error-1");
    }
    let overlay = ["check", ".", "--overlay", "../edited", "--json"];
    let good = invoke(&check, "", 0);
    assert_eq!(good["coverage"]["proved"], 4);
    let mut old = good.clone();
    old["coverage"].as_object_mut().unwrap().remove("units");
    assert!(rox::work::work(&old.to_string()).is_ok());
    let mut fake = good.clone();
    fake["coverage"]["units"]["selected"] = json!(1);
    assert!(rox::work::work(&fake.to_string()).is_err());
    let summary = output(&["check", "."], "", 0);
    assert!(summary.contains("Blood checks  2 proved  0 remaining") && summary.contains("4 of 4 requested claims proved"));
    review::exercise(&project, &good, &invoke);
    conditional::exercise(&tmp, &invoke, &output);
    if let Some(vsix) = env::var_os("ROX_TEST_VSIX") {
        for example in [project.clone(), Path::new(DATA).join("rust"), Path::new(DATA).join("vox"), Path::new(DATA).join("conditional")] {
            let status = Command::new("node")
                .current_dir(env!("CARGO_MANIFEST_DIR"))
                .args(["--no-warnings", "../editors/vscode/test/installed/try.ts"])
                .arg(&vsix)
                .env("ROX_TEST_PROJECT", &example)
                .env("ROX_TEST_RAT", env::current_exe().unwrap())
                .env("ROX_TEST_CASE", "editor")
                .env_remove("ROX_LIVE_RAT")
                .env_remove("ROX_TEST_JOINT")
                .env("XDG_CACHE_HOME", tmp.join("editor-cache"))
                .status()
                .unwrap();
            assert!(status.success(), "Installed UniRox client checks failed for {}.", example.display());
        }
    }
    assert_eq!(invoke(&check, "toolchain", 0)["sources"], good["sources"]);
    assert_eq!(invoke(&check, "supplied", 0)["sources"], good["sources"]);
    let separate = ["check", ".", "--out", "../proofs", "--json"];
    assert_eq!(invoke(&separate, "", 0)["verdicts"], good["verdicts"]);
    assert!(tmp.join("proofs/evidence.json").is_file());
    for path in ["./proofs", "../project/proofs", "."] {
        assert_eq!(invoke(&["check", ".", "--out", path, "--json"], "", 2)["format"], "rox-claims-error-1");
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&project, tmp.join("alias")).unwrap();
        assert_eq!(invoke(&["check", ".", "--out", "../alias/proofs", "--json"], "", 2)["format"], "rox-claims-error-1");
        assert!(!project.join("proofs").exists());
    }
    assert_eq!(invoke(&["check", ".", "--fresh", "--json"], "", 0)["run"]["operation"], "prove");
    assert_eq!(invoke(&["replay", ".", "--json"], "", 0)["verdicts"], good["verdicts"]);
    // Even an otherwise valid record cannot make a skipped check current.
    let skipped = invoke(&["replay", ".", "--json"], "skipped", 2);
    assert_eq!(skipped["format"], "rox-claims-error-1");
    assert!(skipped.get("verdicts").is_none());
    let stale = invoke(&["replay", ".", "--overlay", "../edited", "--json"], "", 2);
    let message = stale["message"].as_str().unwrap();
    assert!(message.contains("bridge/under.cpp") && message.contains("pair_is_under"));
    assert!(stale.get("verdicts").is_none() && stale.get("evidence").is_none());
    assert_eq!(invoke(&["replay", ".", "--json"], "", 0)["verdicts"], good["verdicts"]);
    let bad = invoke(&overlay, "", 1);
    assert_eq!(bad["coverage"]["proved"], 3);
    assert_eq!(bad["coverage"]["refuted"], 1);
    assert_eq!(fs::read_to_string(&source).unwrap(), original);
    let safety = ["check", ".", "--claim", "pair_safe", "--overlay", "../edited", "--json"];
    assert_eq!(invoke(&safety, "", 0)["coverage"]["proved"], 1);
    assert_eq!(invoke(&["replay", ".", "--overlay", "../edited", "--json"], "", 1)["verdicts"], bad["verdicts"]);
    let work = rox::work::work(&bad.to_string()).unwrap();
    assert_eq!(work["items"][0]["preserve"].as_array().unwrap().len(), 3);
    assert!(work["items"][0]["why"][0]["message"].as_str().unwrap().contains("2147483648"));
    let diff = rox::compare::compare(&good.to_string(), &bad.to_string()).unwrap();
    assert_eq!(diff.lost, 1);
    assert_eq!(diff.changes[0].claim.as_deref(), Some("pair_is_under"));
    assert_eq!(diff.changes[0].new, Some(grotto_verdicts::Verdict::Refuted));
    for case in ["assumption", "weaker", "cpp-domain"] {
        let changed = invoke(&check, case, 0);
        let diff = rox::compare::compare(&good.to_string(), &changed.to_string()).unwrap();
        assert!(!diff.passed && diff.review.unwrap().len() == 1);
    }
    for case in ["target", "compiler"] {
        let changed = invoke(&check, case, 0);
        let diff = rox::compare::compare(&good.to_string(), &changed.to_string()).unwrap();
        assert_eq!((diff.lost, diff.changes.len()), (1, 1));
        assert_eq!(diff.changes[0].claim.as_deref(), Some("pair_is_under"));
        assert_eq!(diff.changes[0].reason, "build changed");
    }
    let reordered = invoke(&check, "reordered", 0);
    assert!(rox::compare::compare(&good.to_string(), &reordered.to_string()).unwrap().passed);
    let manifest = fs::read_to_string(project.join("rox.toml")).unwrap();
    // A name alone does not identify the reviewed C++ implementation.
    fs::write(&source, format!("{original}// a different file\n")).unwrap();
    for op in ["check", "prove", "replay"] {
        let refused = invoke(&[op, ".", "--json"], "other-body", 2);
        assert!(refused["message"].as_str().unwrap().contains("FK::under") && refused.get("verdicts").is_none());
    }
    let mut unreviewed = good.clone();
    unreviewed["evidence"]["inputs"][2]["sha256"] = json!(sha256(&fs::read(&source).unwrap()));
    assert!(rox::work::work(&unreviewed.to_string()).unwrap_err().contains("FK::under"));
    assert!(rox::compare::compare(&good.to_string(), &unreviewed.to_string()).unwrap_err().contains("FK::under"));
    fs::write(&source, &original).unwrap();
    assert_eq!(invoke(&check, "other-flags", 2)["format"], "rox-claims-error-1");
    fs::write(project.join("rox.toml"), manifest.replace("FK::under", "FK::other")).unwrap();
    assert_eq!(invoke(&check, "other-symbol", 2)["format"], "rox-claims-error-1");
    let subject = manifest.replace("\"under\"", "\"renamed\"");
    fs::write(project.join("rox.toml"), &subject).unwrap();
    let moved = invoke(&check, "subject", 0);
    fs::write(project.join("rox.toml"), manifest).unwrap();
    let diff = rox::compare::compare(&good.to_string(), &moved.to_string()).unwrap();
    assert_eq!((diff.lost, diff.changes.len(), diff.review.unwrap().len()), (1, 1, 1));
    assert_eq!(diff.changes[0].claim.as_deref(), Some("pair_is_under"));
    for case in [
        "digest",
        "missing",
        "duplicate",
        "no-kernel",
        "no-return",
        "wrong-return",
        "wrong-theorem",
        "bad-label",
        "no-sites",
        "wrong-owner",
        "wrong-tool",
        "out-of-order",
        "damage",
        "example",
    ] {
        assert_eq!(invoke(&check, case, 2)["format"], "rox-claims-error-1", "{case}");
    }
    for case in ["no-witness", "equal", "ambiguous", "noncanonical", "spurious-return"] {
        invoke(&overlay, case, 2);
    }
    assert_eq!(invoke(&overlay, "trap", 1)["evidence"]["claims"][3]["witness"]["traps"], true);
    assert_eq!(invoke(&["prove", ".", "--json"], "reused", 2)["format"], "rox-claims-error-1");
    assert_eq!(invoke(&check, "unknown", 2)["coverage"]["proved"], 3);
    assert_eq!(
        invoke(&["coverage", ".", "--claim", "pair_post", "--claim", "pair_safe", "--json"], "", 0)["run"]["selection"],
        json!(["pair_safe", "pair_post"])
    );
    let sites = invoke(&["check", ".", "--claim", "pair_checks", "--json"], "", 0);
    assert_eq!(sites["verdicts"]["functions"][0]["verdict"], "partial");
    for case in ["no-model", "bad-digest", "bad-call", "bad-path", "bad-folder", "bad-supply", "wrong-supplier", "unknown-checked"] {
        assert_eq!(invoke(&check, case, 2)["format"], "rox-claims-error-1");
    }
    fs::create_dir_all(tmp.join("edited/words")).unwrap();
    fs::write(tmp.join("edited/words/new.antt"), "").unwrap();
    assert!(invoke(&overlay, "new-input", 2)["message"].as_str().unwrap().contains("new.antt"));
    fs::write(tmp.join("edited/words/new.blood"), "").unwrap();
    assert!(invoke(&overlay, "", 2)["message"].as_str().unwrap().contains("listing"));
    fs::create_dir_all(project.join("words/nested")).unwrap();
    fs::write(project.join("words/nested/new.blood"), "").unwrap();
    assert!(invoke(&check, "", 2)["message"].as_str().unwrap().contains("listing"));
    fs::remove_file(project.join("words/nested/new.blood")).unwrap();
    invoke(&check, "stale", 2);
    let vox = Path::new(DATA).join("vox");
    copy_files(&vox, &project);
    copy_files(&vox.join("postage"), &project.join("postage"));
    let rate = "postage/rate.ml";
    let original = fs::read_to_string(project.join(rate)).unwrap();
    fs::create_dir_all(tmp.join("edited/postage")).unwrap();
    fs::write(tmp.join("edited").join(rate), original.replace("< 5000", "< 5001")).unwrap();
    let good = invoke(&check, "", 0);
    let bad = invoke(&overlay, "", 1);
    assert_eq!(rox::compare::compare(&good.to_string(), &bad.to_string()).unwrap().lost, 1);
    let note = bad["verdicts"]["functions"][0]["why"][0]["message"].as_str().unwrap();
    assert!(note.contains("Refuted in the Vox model at (subtotal = 5000)") && note.contains("standard(5000, 499)"));
    assert_eq!(invoke(&["replay", ".", "--overlay", "../edited", "--json"], "", 1)["verdicts"], bad["verdicts"]);
    for case in ["false-kernels", "no-model-check"] {
        invoke(&overlay, case, 2);
    }
    let rust = Path::new(DATA).join("rust");
    copy_files(&rust, &project);
    copy_files(&rust.join("src"), &project.join("src"));
    let source = "src/lib.rs";
    let original = fs::read_to_string(project.join(source)).unwrap();
    fs::create_dir_all(tmp.join("edited/src")).unwrap();
    fs::write(tmp.join("edited").join(source), original.replace("n / 2", "n / n")).unwrap();
    let good = invoke(&check, "", 0);
    for case in ["one-answer", "claims-safe"] {
        assert_eq!(invoke(&check, case, 2)["format"], "rox-claims-error-1");
    }
    let bad = invoke(&overlay, "", 1);
    assert_eq!(bad["coverage"]["open"], 1);
    let warning = output(&["check", ".", "--overlay", "../edited"], "", 1);
    assert!(warning.contains("proved  safe") && warning.contains("open  never panics") && warning.contains("n == 0"));
    assert_eq!(bad["statements"], good["statements"]);
    assert_eq!(rox::compare::compare(&good.to_string(), &bad.to_string()).unwrap().lost, 1);
    assert_eq!(invoke(&["replay", ".", "--overlay", "../edited", "--json"], "", 1)["verdicts"], bad["verdicts"]);
    assert_eq!(invoke(&["prove", ".", "--json"], "", 0)["verdicts"], good["verdicts"]);
    println!("UniRox client checks passed with simulated Rat records.");
    if env::var_os("ROX_TEST_EDITOR").is_some() {
        let status = Command::new("node")
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .args(["--test", "../editors/vscode/test/project.test.ts"])
            .env("ROX_TEST_RAT", env::current_exe().unwrap())
            .env("ROX_PROGRAM", env!("CARGO_BIN_EXE_rox"))
            .status()
            .unwrap();
        assert!(status.success(), "Editor and CLI project checks failed.");
    }
}
