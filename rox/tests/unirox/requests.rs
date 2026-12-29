//! Changes between live requests. Both tests use a private Rat cache.
use super::{Project, Value, env, fs, json, sha256};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

#[test]
#[ignore = "needs Rat claims and the Rattle prover"]
fn superseded() {
    let p = Project::new("tests/unirox/rust");
    let clean = p.request("check", false, 0);
    let turns = p.dir.join("rat-cache/claims/turns");
    // Wait for Rat to register the older request. Do not guess at the
    // duration of a proof or write to Rat's cancellation state.
    thread::scope(|scope| {
        let older = scope.spawn(|| p.command(&p.rox, &["prove", "project", "--out", "obsolete", "--json"], 2));
        let start = Instant::now();
        while !turns.read_dir().is_ok_and(|mut entries| entries.next().is_some()) {
            assert!(!older.is_finished() && start.elapsed() < Duration::from_secs(30), "no pending Rat request");
            thread::sleep(Duration::from_millis(10));
        }
        let newest = p.request("check", false, 0);
        assert_eq!(newest["run"]["claims"][0]["run"], "reused");
        assert_eq!(newest["evidence"], clean["evidence"]);
        let stopped = older.join().unwrap();
        assert_eq!(stopped["format"], "rox-claims-error-1");
        assert!(stopped["message"].as_str().unwrap().contains("superseded"), "{stopped}");
        assert!(stopped.get("verdicts").is_none() && stopped.get("evidence").is_none());
    });
    assert!(!p.dir.join("obsolete").exists());
    assert_eq!(p.evidence(), clean["evidence"]);
}

fn engine(p: &mut Project, program: &Path) -> String {
    assert!(program.is_absolute() && program.is_file());
    let digest = sha256(&fs::read(program).unwrap());
    let file = p.dir.join("engines.toml");
    let config = json!({"rox":{"program":program}});
    fs::write(&file, toml::to_string(&config).unwrap()).unwrap();
    p.engines = Some(file);
    eprintln!("engine sha256 {digest}");
    digest
}

fn rox_digest(report: &Value) -> &Value {
    let tools = report["evidence"]["tools"].as_array().unwrap();
    &tools.iter().find(|row| row["name"] == "rox").unwrap()["sha256"]
}

#[test]
#[ignore = "needs two Rust engine builds, Rat claims and the Rattle prover"]
fn replaced_engine() {
    let mut p = Project::new("tests/unirox/rust");
    let original = super::files(&p.root);
    let first = p.rox.clone();
    let second = PathBuf::from(env::var_os("ROX_OTHER_PROGRAM").unwrap_or_else(|| env!("CARGO_BIN_EXE_rox").into()));
    let one = engine(&mut p, &first);
    assert_ne!(one, sha256(&fs::read(&second).unwrap()), "set ROX_OTHER_PROGRAM to a different build of Rox");
    let before = p.request("check", false, 0);
    assert_eq!(rox_digest(&before), &one);
    assert_eq!(p.request("check", false, 0)["run"]["claims"][0]["run"], "reused");
    let saved = super::files(&p.dir.join("proofs"));
    let two = engine(&mut p, &second);
    let refused = p.request("replay", false, 2);
    assert!(refused["message"].as_str().unwrap().contains("differs"), "{refused}");
    assert_eq!(super::files(&p.dir.join("proofs")), saved);
    let fresh = p.request("check", false, 0);
    assert_eq!(fresh["run"]["claims"][0]["run"], "fresh");
    assert_eq!(rox_digest(&fresh), &two);
    assert_eq!(p.request("check", false, 0)["run"]["claims"][0]["run"], "reused");
    assert_eq!(p.request("replay", false, 0)["evidence"], fresh["evidence"]);
    assert_eq!(super::files(&p.root), original);
}
