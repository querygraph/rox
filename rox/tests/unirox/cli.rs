//! This binary is both the test and, only when its child calls it, the stand-in for Rat.
use rox::rules::sha256;
use serde_json::{Value, json};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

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
    let operation = args[1].as_str();
    let project = Path::new(&args[2]);
    assert_eq!(args.last().unwrap(), "--json");
    let option = |key| args.windows(2).find(|p| p[0] == key).map(|p| Path::new(&p[1]));
    let out = option("--out").unwrap();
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
    if !changed && case != "example" {
        evidence["claims"][3]["theorem"] = json!("boxproof.checked_exact_pair");
    }
    if !picks.is_empty() {
        for doc in [&mut run, &mut evidence] {
            doc["selection"] = json!(picks);
            doc["claims"].as_array_mut().unwrap().retain(|r| picks.iter().any(|n| r["name"] == *n));
        }
    }
    run["operation"] = json!(operation);
    if operation != "check" {
        for step in run["claims"].as_array_mut().unwrap() {
            step["run"] = json!(if operation == "replay" { "replayed" } else { "fresh" });
        }
    }
    let path = out.join("evidence.json");
    if operation == "replay" && changed && path.is_file() && read(&path)["claims"][3]["verdict"] == "proved" {
        println!("{}", read(&Path::new(DATA).join("stale/run.json")));
        return 2;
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
        "no-kernel" => rows[3]["checkers"] = json!(["antt-new"]),
        "no-witness" => rows[3]["witness"] = Value::Null,
        "equal" => rows[3]["witness"]["results"]["specification"] = json!("4294967296"),
        "trap" => {
            rows[3]["witness"].as_object_mut().unwrap().remove("results");
            rows[3]["witness"]["traps"] = json!(true);
        }
        "ambiguous" => rows[3]["witness"]["traps"] = json!(true),
        "weaker" => rows[3]["statement"] = json!("result fits in 64 bits"),
        "assumption" => rows[3]["given"] = json!(["a = 0"]),
        "wrong-owner" => rows[3]["owner"] = json!("lox"),
        "wrong-tool" => rows[3]["tools"] = json!(["not-recorded"]),
        "out-of-order" => run["selection"].as_array_mut().unwrap().reverse(),
        "unknown" => {
            rows[1]["verdict"] = json!("unknown");
            rows[1]["checkers"] = json!([]);
            run["exit"] = json!(2);
        }
        "reused" => run["claims"][0]["run"] = json!("reused"),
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
    let invoke = |args: &[&str], case: &str, exit: i32| {
        let output = Command::new(env!("CARGO_BIN_EXE_rox"))
            .current_dir(&project)
            .args(args)
            .env("ROX_RAT", env::current_exe().unwrap())
            .env("ROX_TEST_CASE", case)
            .env("XDG_CACHE_HOME", tmp.join("cache"))
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(exit), "{args:?} {case} {}", String::from_utf8_lossy(&output.stderr));
        serde_json::from_slice::<Value>(&output.stdout).unwrap_or_else(|_| panic!("{args:?} {case}: {}", String::from_utf8_lossy(&output.stderr)))
    };
    let check = ["check", ".", "--json"];
    let listed = invoke(&["list-claims", ".", "--json"], "", 0);
    assert_eq!(listed["claims"][3]["name"], "pair_is_under");
    assert_eq!(listed["units"][1]["symbol"], "FK::under");
    let overlay = ["check", ".", "--overlay", "../edited", "--json"];
    let good = invoke(&check, "", 0);
    assert_eq!(good["coverage"]["proved"], 4);
    assert_eq!(invoke(&["check", ".", "--fresh", "--json"], "", 0)["run"]["operation"], "prove");
    assert_eq!(invoke(&["replay", ".", "--json"], "", 0)["verdicts"], good["verdicts"]);
    let stale = invoke(&["replay", ".", "--overlay", "../edited", "--json"], "", 2);
    assert!(stale["message"].as_str().unwrap().contains("bridge/under.cpp") && stale.get("verdicts").is_none());
    let bad = invoke(&overlay, "", 1);
    assert_eq!(bad["coverage"]["proved"], 3);
    assert_eq!(bad["coverage"]["refuted"], 1);
    assert_eq!(fs::read_to_string(&source).unwrap(), original);
    assert_eq!(invoke(&["replay", ".", "--overlay", "../edited", "--json"], "", 1)["verdicts"], bad["verdicts"]);
    let work = rox::work::work(&bad.to_string()).unwrap();
    assert_eq!(work["items"][0]["preserve"].as_array().unwrap().len(), 3);
    assert!(work["items"][0]["why"][0]["message"].as_str().unwrap().contains("2147483648"));
    let diff = rox::compare::compare(&good.to_string(), &bad.to_string()).unwrap();
    assert_eq!(diff.lost, 1);
    assert_eq!(diff.changes[0].claim.as_deref(), Some("pair_is_under"));
    assert_eq!(diff.changes[0].new, Some(grotto_verdicts::Verdict::Refuted));
    for case in ["assumption", "weaker"] {
        let changed = invoke(&check, case, 0);
        let diff = rox::compare::compare(&good.to_string(), &changed.to_string()).unwrap();
        assert!(!diff.passed && diff.review.unwrap().len() == 1);
    }
    for case in
        ["digest", "missing", "duplicate", "no-kernel", "no-return", "bad-label", "no-sites", "wrong-owner", "wrong-tool", "out-of-order", "damage", "example"]
    {
        assert_eq!(invoke(&check, case, 2)["format"], "rox-claims-error-1", "{case}");
    }
    for case in ["no-witness", "equal", "ambiguous"] {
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
    invoke(&check, "stale", 2);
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
