//! End-to-end acceptance with a real Rat and installed engines. No engine
//! or Rat response is constructed here. Run the tests serially.
use rox::rules::sha256;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    time::Instant,
};

const MIXED: &str = "../box-antt/examples";
const SHIFT: &str = "bridge/under.cpp";

#[path = "unirox/requests.rs"]
mod requests;

fn files(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn read(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let kind = entry.file_type().unwrap();
            if kind.is_dir() {
                read(root, &path, out);
            } else {
                assert!(kind.is_file(), "unexpected link in {}", path.display());
                out.insert(path.strip_prefix(root).unwrap().into(), fs::read(path).unwrap());
            }
        }
    }
    let mut all = BTreeMap::new();
    read(root, root, &mut all);
    all
}

struct Project {
    dir: PathBuf,
    root: PathBuf,
    rox: PathBuf,
    rat: PathBuf,
    engines: Option<PathBuf>,
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

impl Project {
    fn new(example: &str) -> Self {
        let rat = PathBuf::from(env::var_os("ROX_RAT").expect("Set ROX_RAT to the absolute path of a Rat with claims."));
        let rox = PathBuf::from(env::var_os("ROX_PROGRAM").unwrap_or_else(|| env!("CARGO_BIN_EXE_rox").into()));
        for (name, binary, pin_var) in [("rat", &rat, "ROX_RAT_SHA256"), ("rox", &rox, "ROX_PROGRAM_SHA256")] {
            assert!(binary.is_absolute() && binary.is_file(), "expected the absolute path to {name}");
            let digest = sha256(&fs::read(binary).unwrap());
            eprintln!("{name} sha256 {digest}");
            if let Ok(pin) = env::var(pin_var) {
                assert_eq!(digest, pin, "unexpected {name} binary");
            }
        }
        let dir = env::temp_dir().join(format!("rox-live-{}", rox::rattle::unique()));
        fs::create_dir(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        let root = dir.join("project");
        let project = Self { dir, root, rox, rat, engines: None };
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join(example);
        let mut inputs = files(&source);
        if example == MIXED {
            inputs.retain(|name, _| name == Path::new("rox.toml") || name.starts_with("bridge") || name.starts_with("words"));
            // The Intel Mac uses the Linux FTLC runner. Only the Lox call targets Linux.
            if let Ok(target) = env::var("LOX_TARGET") {
                let manifest = inputs.get_mut(Path::new("rox.toml")).unwrap();
                let value = String::from_utf8(manifest.clone()).unwrap().replace("engine = \"lox\"", &format!("engine = \"lox\"\ntarget = {target:?}"));
                *manifest = value.into_bytes();
            }
        }
        for (name, bytes) in inputs {
            let path = project.root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        project
    }

    fn command(&self, binary: &Path, args: &[&str], exit: i32) -> Value {
        let start = Instant::now();
        let mut cmd = Command::new(binary);
        if let Some(file) = &self.engines {
            cmd.env("RAT_ENGINES", file);
        }
        let output = cmd
            .args(args)
            .current_dir(&self.dir)
            .env("RAT_CACHE", self.dir.join("rat-cache"))
            .env("ROX_RAT", &self.rat)
            .env_remove("ROX_TEST_RAT")
            .env_remove("ROX_TEST_CASE")
            .env_remove("ROX_TEST_EDITOR")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        eprintln!("{} {args:?} → {:?} in {:.1}s", binary.file_name().unwrap().to_string_lossy(), output.status.code(), start.elapsed().as_secs_f64());
        assert_eq!(output.status.code(), Some(exit), "{args:?}\n{stderr}\n{}", stdout.chars().take(2500).collect::<String>());
        serde_json::from_slice(&output.stdout).unwrap_or_else(|e| panic!("invalid JSON from {args:?}: {e} {stderr}"))
    }

    fn request(&self, op: &str, overlay: bool, exit: i32) -> Value {
        let mut args = vec![op, "project", "--out", "proofs", "--json"];
        if overlay {
            args.extend(["--overlay", "edited"]);
        }
        let report = self.command(&self.rox, &args, exit);
        assert_eq!(report["exit"], exit);
        if exit == 2 {
            assert_eq!(report["format"], "rox-claims-error-1");
            assert!(report.get("verdicts").is_none());
        } else {
            assert_eq!(report["format"], "rox-claims-1");
            assert_eq!(report["run"]["operation"], op);
            assert!(report["evidence"].get("example").is_none() && report["evidence"].get("synthetic_test").is_none());
            assert_eq!(report["evidence"], self.evidence());
            assert_eq!(report["run"]["evidence"]["sha256"], sha256(&fs::read(self.dir.join("proofs/evidence.json")).unwrap()));
        }
        report
    }

    fn evidence(&self) -> Value {
        serde_json::from_slice(&fs::read(self.dir.join("proofs/evidence.json")).unwrap()).unwrap()
    }

    fn overlay(&self, file: &str, edit: impl FnOnce(&str) -> String) {
        let editable = self.dir.join("edited");
        if editable.exists() {
            fs::remove_dir_all(&editable).unwrap();
        }
        let target = editable.join(file);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        let original = fs::read_to_string(self.root.join(file)).unwrap();
        let after = edit(&original);
        assert_ne!(after, original);
        fs::write(target, after).unwrap();
    }

    fn stale(&self, file: &str) {
        let saved = files(&self.dir.join("proofs"));
        let stale = self.request("replay", true, 2);
        assert!(stale["message"].as_str().unwrap().contains(file), "{stale}");
        assert_eq!(saved, files(&self.dir.join("proofs")), "replay rewrote evidence");
    }

    fn compare(&self, before: &Value, after: &Value, expected: &str) {
        for (name, value) in [("base.json", before), ("edit.json", after)] {
            fs::write(self.dir.join(name), serde_json::to_vec(value).unwrap()).unwrap();
        }
        let diff = self.command(&self.rox, &["compare", "base.json", "edit.json"], 1);
        assert_eq!(diff["lost"], 1);
        assert_eq!(diff["changes"][0]["claim"], expected);
        let work = self.command(&self.rox, &["work", "edit.json"], 0);
        assert_eq!(work["items"].as_array().unwrap().len(), 1);
    }
}

#[test]
#[ignore = "needs Rat claims, Box, Blood, Lox, FTLC and both AnTT kernels"]
fn mixed_project() {
    let p = Project::new(MIXED);
    let original = files(&p.root);
    let output = p.dir.join("proofs");
    let direct = p.command(&p.rat, &["claims", "check", p.root.to_str().unwrap(), "--out", output.to_str().unwrap(), "--json"], 0);
    assert_eq!(direct["format"], "rat-claims-1");
    assert_eq!(direct["selection"], json!(["pair_checks", "pair_safe", "pair_post", "pair_is_under"]));
    let record = p.evidence();
    assert_eq!(direct["evidence"]["sha256"], sha256(&fs::read(output.join("evidence.json")).unwrap()));
    eprintln!("calls {}\ntools {}", record["calls"], record["tools"]);
    let saved = files(&p.dir.join("proofs"));
    let good = p.request("replay", false, 0);
    assert_eq!(good["evidence"], record);
    assert_eq!(files(&p.dir.join("proofs")), saved);
    assert_eq!(good["coverage"]["proved"], 4);
    assert_eq!(record["claims"][0]["counts"], json!({"proved":2,"remaining":0}));
    assert_eq!(record["claims"][3]["returns"], "boxproof.checked_safe_pair");
    let unchanged = p.request("check", false, 0);
    assert!(unchanged["run"]["claims"].as_array().unwrap().iter().all(|row| row["run"] == "reused"));
    let selected = p.command(&p.rox, &["check", "project", "--claim", "pair_post", "--claim", "pair_safe", "--out", "selection", "--json"], 0);
    assert_eq!(selected["run"]["selection"], json!(["pair_safe", "pair_post"]));
    assert_eq!(selected["coverage"]["units"]["names"], json!(["pair"]));
    let equality = p.command(&p.rox, &["check", "project", "--file", SHIFT, "--out", "equality", "--json"], 0);
    assert_eq!(equality["run"]["selection"], json!(["pair_is_under"]));
    assert_eq!(equality["coverage"]["units"]["names"], json!(["pair", "under"]));
    let companion = p.command(&p.rox, &["replay", "project", "--file", "bridge/Proof.antt", "--out", "equality", "--json"], 0);
    assert_eq!(companion["verdicts"], equality["verdicts"]);
    for file in ["words/words.blood", "bridge/Spec.antt", "bridge/Proof.antt"] {
        p.overlay(file, |text| format!("{text}\n"));
        p.stale(file);
    }
    p.overlay(SHIFT, |text| text.replace("<< 32", "<< 31"));
    p.stale(SHIFT);
    let bad = p.request("check", true, 1);
    assert_eq!(bad["coverage"]["proved"], 3);
    assert_eq!(bad["coverage"]["refuted"], 1);
    assert!(bad["run"]["claims"].as_array().unwrap()[..3].iter().all(|row| row["run"] == "reused"));
    let witness = &bad["evidence"]["claims"][3]["witness"];
    assert_eq!(witness["inputs"], json!({"a":"1","b":"0"}));
    assert_eq!(witness["results"], json!({"pair":"4294967296","specification":"2147483648"}));
    assert_eq!(witness["checked_by"].as_array().unwrap().len(), 2);
    assert_eq!(p.request("replay", true, 1)["verdicts"], bad["verdicts"]);
    p.compare(&good, &bad, "pair_is_under");
    let repaired = p.request("prove", false, 0);
    assert_eq!(repaired["verdicts"], good["verdicts"]);
    assert_eq!(p.request("replay", false, 0)["verdicts"], good["verdicts"]);
    assert_eq!(files(&p.root), original);
    let artifact = repaired["evidence"]["claims"][3]["artifacts"][0].as_str().unwrap();
    fs::rename(p.dir.join("proofs").join(artifact), p.dir.join("withheld")).unwrap();
    p.request("replay", false, 2);
}

#[test]
#[ignore = "needs the mixed project tools and a local quoted header"]
fn header_only() {
    let p = Project::new(MIXED);
    let file = p.root.join(SHIFT);
    let header = "bridge/packing.hpp";
    fs::write(p.root.join(header), "// packed words\n").unwrap();
    fs::write(&file, format!("#include \"packing.hpp\"\n{}", fs::read_to_string(&file).unwrap())).unwrap();
    let clean = p.request("prove", false, 0);
    assert!(clean["sources"][header].is_string());
    p.overlay(header, |text| format!("{text}// different revision\n"));
    p.stale(header);
    assert_eq!(p.request("replay", false, 0)["verdicts"], clean["verdicts"]);
}

#[test]
#[ignore = "needs the mixed project tools and FTLC project includes"]
fn nearer_header() {
    let p = Project::new(MIXED);
    let file = p.root.join(SHIFT);
    let header = "packing.hpp";
    let nearer = "bridge/packing.hpp";
    fs::write(p.root.join(header), "// packed words\n").unwrap();
    fs::write(&file, format!("#include \"{header}\"\n{}", fs::read_to_string(&file).unwrap())).unwrap();
    let selected = ["project", "--claim", "pair_is_under", "--out", "proofs", "--json"];
    let request = |op, overlay, exit| {
        let mut args = vec![op];
        args.extend(selected);
        if overlay {
            args.extend(["--overlay", "edited"]);
        }
        p.command(&p.rox, &args, exit)
    };
    let clean = request("prove", false, 0);
    assert!(clean["sources"][header].is_string());
    assert!(clean["evidence"]["inputs"].as_array().unwrap().iter().any(|i| i["path"] == nearer && i["absent"] == true));
    let saved = files(&p.dir.join("proofs"));
    fs::create_dir_all(p.dir.join("edited/bridge")).unwrap();
    fs::copy(p.root.join(header), p.dir.join("edited").join(nearer)).unwrap();
    let stale = request("replay", true, 2);
    assert_eq!(stale["format"], "rox-claims-error-1");
    assert!(stale.get("verdicts").is_none());
    assert!(stale["message"].as_str().unwrap().contains(nearer), "{stale}");
    assert_eq!(saved, files(&p.dir.join("proofs")));
    assert_eq!(request("replay", false, 0)["verdicts"], clean["verdicts"]);
}

fn single_language(engine: &str, claim: &str, name: &str, edit: (&str, &str), verdict: &str) -> Value {
    let p = Project::new(&format!("tests/unirox/{engine}"));
    let original = files(&p.root);
    let checked = p.request("check", false, 0);
    eprintln!("calls {}\ntools {}", checked["evidence"]["calls"], checked["evidence"]["tools"]);
    assert_eq!(p.request("replay", false, 0)["verdicts"], checked["verdicts"]);
    p.overlay(name, |text| text.replace(edit.0, edit.1));
    p.stale(name);
    let bad = p.request("check", true, 1);
    assert_eq!(bad["evidence"]["claims"][0]["verdict"], verdict);
    assert_eq!(p.request("replay", true, 1)["verdicts"], bad["verdicts"]);
    p.compare(&checked, &bad, claim);
    assert_eq!(p.request("prove", false, 0)["verdicts"], checked["verdicts"]);
    assert_eq!(p.request("replay", false, 0)["verdicts"], checked["verdicts"]);
    assert_eq!(files(&p.root), original);
    bad
}

#[test]
#[ignore = "needs Rat claims and the Rattle prover"]
fn rust() {
    let bad = single_language("rust", "half_safe", "src/lib.rs", ("n / 2", "n / n"), "open");
    assert!(bad["verdicts"]["functions"][0]["why"][0]["message"].as_str().unwrap().contains("n == 0"));
}

#[test]
#[ignore = "needs Rat claims and the Rattle prover"]
fn unsupported_rust() {
    let p = Project::new("tests/unirox/rust");
    let second = p.root.join("other");
    fs::create_dir_all(second.join("src")).unwrap();
    fs::write(second.join("Cargo.toml"), "[package]\nname = \"other\"\nversion = \"0.1.0\"\nedition = \"2024\"\n").unwrap();
    fs::write(second.join("src/lib.rs"), "pub fn identity<T>(value: T) -> T { value }\n").unwrap();
    let manifest = p.root.join("rox.toml");
    let extra = r#"
[[unit]]
name = "identity"
engine = "rox"
source = "other/src/lib.rs"
symbol = "identity"
target = "x86_64-linux"

[[claim]]
name = "identity_safe"
owner = "rox"
kind = "safety"
units = ["identity"]
"#;
    fs::write(&manifest, fs::read_to_string(&manifest).unwrap() + extra).unwrap();
    let original = files(&p.root);
    // An unsupported question is part of a current record. Exit 2 on a
    // stale snapshot would instead have no current verdicts at all.
    let mut record = None;
    for op in ["check", "replay"] {
        let report = p.command(&p.rox, &[op, "project", "--out", "proofs", "--json"], 2);
        assert_eq!(report["format"], "rox-claims-1", "{report}");
        assert_eq!(report["exit"], 2);
        assert_eq!(report["run"]["selection"], json!(["half_safe", "identity_safe"]));
        assert_eq!(report["coverage"]["proved"], 1);
        assert_eq!(report["coverage"]["unknown"], 1);
        let evidence = p.evidence();
        assert_eq!(report["evidence"], evidence);
        assert!(evidence.get("example").is_none() && evidence.get("synthetic_test").is_none());
        assert_eq!(evidence["claims"][0]["verdict"], "proved");
        assert_eq!(evidence["claims"][1]["verdict"], "unknown");
        assert_eq!(evidence["claims"][1]["checkers"], json!([]));
        assert!(report["statements"][1]["digest"].is_null());
        if let Some(saved) = record.replace(evidence) {
            assert_eq!(report["evidence"], saved);
        }
    }
    assert_eq!(files(&p.root), original);
}

#[test]
#[ignore = "needs Rat claims and Vox with its OxCaml toolchain"]
fn ox_caml() {
    let bad = single_language("vox", "quote_standard", "postage/rate.ml", ("< 5000", "< 5001"), "refuted");
    let row = &bad["evidence"]["claims"][0];
    assert_eq!(row["checkers"], json!([]));
    assert_eq!(row["witness"]["checked_by"], json!(["vox"]));
    assert_eq!(row["witness"]["inputs"]["subtotal"], "5000");
    assert!(bad["verdicts"]["functions"][0]["why"][0]["message"].as_str().unwrap().contains("499"));
}
