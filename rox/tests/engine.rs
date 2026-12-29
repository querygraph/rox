//! Exercise the interface Rat uses to ask Rox about a Rust library.
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

struct Trial(PathBuf);

impl Trial {
    fn new() -> Self {
        let folder = std::env::temp_dir().join(format!("rox-engine-{}", rox::rattle::unique()));
        fs::create_dir(&folder).unwrap();
        let trial = Self(folder);
        trial.copy("original");
        trial
    }

    fn copy(&self, name: &str) {
        let to = self.0.join(name);
        fs::create_dir_all(to.join("src")).unwrap();
        for path in ["Cargo.toml", "src/lib.rs", "rox.toml"] {
            fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/unirox/rust").join(path), to.join(path)).unwrap();
        }
    }

    fn invoke(&self, request: &Value, out: &str, exit: i32) -> Value {
        fs::write(self.0.join("request.json"), request.to_string()).unwrap();
        let result = Command::new(env!("CARGO_BIN_EXE_rox")).current_dir(&self.0).args(["claims", "request.json", "--out", out]).output().unwrap();
        assert_eq!(result.status.code(), Some(exit), "{out} {} {}", String::from_utf8_lossy(&result.stdout), String::from_utf8_lossy(&result.stderr));
        if result.stdout.is_empty() {
            assert_eq!(exit, 2);
            return Value::Null;
        }
        let run: Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(run["format"], "engine-run-1");
        assert_eq!(run["exit"], exit);
        run
    }

    fn result(&self, folder: &str) -> Value {
        let text = fs::read_to_string(self.0.join(folder).join("result.json")).unwrap();
        assert!(!text.contains(self.0.to_str().unwrap()));
        let record: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(record["format"], "engine-claims-1");
        record
    }
}

impl Drop for Trial {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn request(root: &str, saved: Option<&str>) -> Value {
    let mut record: Value = serde_json::from_str(include_str!("unirox/rust.json")).unwrap();
    record["root"] = json!(root);
    if let Some(saved) = saved {
        record["operation"] = json!("replay");
        record["saved"] = json!(saved);
    }
    record
}

#[test]
fn invalid_requests_stop_before_proving_and_unsupported_code_is_unknown() {
    let trial = Trial::new();
    for (key, value) in
        [("engine", json!("other")), ("target", json!("arm64-macos")), ("operation", json!("replay")), ("claims", json!([])), ("extra", json!(true))]
    {
        let mut invalid = request("original", None);
        invalid[key] = value;
        assert_eq!(trial.invoke(&invalid, "bad", 2), Value::Null);
        assert!(!trial.0.join("bad").exists());
    }
    let req = request("original", None);
    assert_eq!(trial.invoke(&req, "original/evidence", 2), Value::Null);
    fs::write(trial.0.join("original/build.rs"), "fn main() { panic!() }").unwrap();
    trial.invoke(&req, "unsupported", 2);
    let result = trial.result("unsupported");
    assert_eq!(result["claims"][0]["verdict"], "unknown");
    assert_eq!(result["claims"][0]["checkers"], json!([]));
    assert_eq!(trial.invoke(&request("original", Some("unsupported")), "same", 2)["changed"], json!([]));
    fs::write(trial.0.join("unsupported/junk"), "extra").unwrap();
    assert_eq!(trial.invoke(&request("original", Some("unsupported")), "extra", 2)["changed"], json!(["junk"]));
}

#[test]
#[ignore = "needs Docker and the pinned Rattle prover"]
fn fresh_replay_edit_and_repair() {
    let trial = Trial::new();
    let check = request("original", None);
    trial.invoke(&check, "good", 0);
    let original = trial.result("good");
    let row = &original["claims"][0];
    assert_eq!(row["verdict"], "proved");
    assert_eq!(row["checkers"], json!(["rattle"]));
    assert!(row["given"][0].as_str().unwrap().contains("x86_64-unknown-linux-gnu"));
    assert_eq!(original["tools"][0]["version"], grotto_prover::rattle());
    assert_eq!(original["tools"][0]["sha256"], grotto_prover::told("sha256"));
    trial.copy("moved");
    let replay = request("moved", Some("good"));
    assert_eq!(trial.invoke(&replay, "second", 0)["changed"], json!([]));
    let file = trial.0.join("moved/src/lib.rs");
    let code = fs::read_to_string(&file).unwrap();
    fs::write(&file, code.replace("n / 2", "n / n")).unwrap();
    assert_eq!(trial.invoke(&replay, "stale", 2)["changed"], json!(["report.json", "result.json"]));
    trial.invoke(&request("moved", None), "changed", 1);
    let changed = trial.result("changed");
    let open = &changed["claims"][0];
    assert_eq!(open["verdict"], "open");
    assert_eq!(open["asked"][0]["verdict"], "proved");
    assert_eq!(open["asked"][1]["verdict"], "open");
    assert!(open["why"][0]["message"].as_str().unwrap().contains("n == 0"));
    assert_eq!(row["statement"], open["statement"]);
    assert_eq!(trial.invoke(&request("moved", Some("changed")), "confirmed", 1)["changed"], json!([]));
    fs::write(&file, &code).unwrap();
    assert_eq!(trial.invoke(&replay, "fixed", 0)["changed"], json!([]));
    assert_eq!(trial.result("fixed"), original);
}
