//! Shared fixture for CLI tests against a real Rat. Never synthesize a response.
use rox::rules::sha256;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    time::Instant,
};

pub(super) const MIXED: &str = "../box-antt/examples";

pub(super) fn files(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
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

pub(super) struct Project {
    pub(super) dir: PathBuf,
    pub(super) root: PathBuf,
    pub(super) rox: PathBuf,
    pub(super) rat: PathBuf,
    pub(super) engines: Option<PathBuf>,
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

impl Project {
    pub(super) fn new(example: &str) -> Self {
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

    pub(super) fn command(&self, binary: &Path, args: &[&str], exit: i32) -> Value {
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

    pub(super) fn request(&self, op: &str, overlay: bool, exit: i32) -> Value {
        let mut args = vec![op, "project", "--out", "proofs", "--json"];
        if overlay {
            args.extend(["--overlay", "edited"]);
        }
        let report = self.command(&self.rox, &args, exit);
        assert_eq!(report["exit"], exit);
        if report["format"] == "rox-claims-error-1" {
            assert_eq!(exit, 2);
            assert!(report.get("verdicts").is_none());
            assert!(report.get("evidence").is_none());
        } else {
            assert_eq!(report["format"], "rox-claims-1");
            assert_eq!(report["run"]["operation"], op);
            assert!(report["evidence"].get("example").is_none() && report["evidence"].get("synthetic_test").is_none());
            assert_eq!(report["evidence"], self.evidence());
            assert_eq!(report["run"]["evidence"]["sha256"], sha256(&fs::read(self.dir.join("proofs/evidence.json")).unwrap()));
        }
        report
    }

    pub(super) fn evidence(&self) -> Value {
        serde_json::from_slice(&fs::read(self.dir.join("proofs/evidence.json")).unwrap()).unwrap()
    }

    pub(super) fn overlay(&self, file: &str, edit: impl FnOnce(&str) -> String) {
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

    pub(super) fn stale(&self, file: &str) {
        let saved = files(&self.dir.join("proofs"));
        let stale = self.request("replay", true, 2);
        assert_eq!(stale["format"], "rox-claims-error-1");
        assert!(stale["message"].as_str().unwrap().contains(file), "{stale}");
        assert_eq!(saved, files(&self.dir.join("proofs")), "replay rewrote evidence");
    }

    pub(super) fn compare(&self, before: &Value, after: &Value, expected: &str) {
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
