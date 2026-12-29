//! Optional cross-project test. PluPlu is read at a fixed commit and never modified.
use serde_json::Value;
use std::{env, fs, process::Command};

/// The last commit where `FK::under` takes two 32-bit words. Its main branch goes on without us.
const PLUPLU: &str = "32b2e1a";

#[test]
#[ignore = "requires BLEAN, PLUPLU, Lox, FTLC, Blood and the portable checker"]
fn one_equality_over_two_extractions() {
    let tmp = tempfile::tempdir().unwrap();
    let plu = env::var_os("PLUPLU").expect("set PLUPLU to the PluPlu checkout");
    let blean = env::var_os("BLEAN").expect("set BLEAN to the 0.0.25 BLean checkout");
    let dir = tmp.path().join("src");
    let tar = tmp.path().join("pluplu.tar");
    let ran = |c: &mut Command| assert!(c.status().unwrap().success(), "{c:?}");
    ran(Command::new("git").arg("-C").arg(&plu).args(["archive", "--output"]).arg(&tar).args([PLUPLU, "src"]));
    ran(Command::new("tar").arg("-xf").arg(&tar).arg("-C").arg(tmp.path()));
    let run = |name: &str, verify: bool, exit: i32| {
        let out = tmp.path().join(name);
        let mut c = Command::new(env!("CARGO_BIN_EXE_box-antt"));
        if verify {
            c.arg("verify").arg(&blean).arg(&out);
        } else {
            c.arg("build").arg(&blean).arg("--out").arg(&out);
        }
        let r = c
            .args(["--only", "blean.kernel.pair", "--spec", "examples/bridge/Spec.antt", "--proof", "examples/bridge/Proof.antt", "--lox"])
            .arg(dir.join("fast_tc.cpp"))
            .args(["--cpp-symbol", "FK::under", "--json"])
            .output()
            .unwrap();
        assert_eq!(r.status.code(), Some(exit), "{c:?}\n{}\n{}", String::from_utf8_lossy(&r.stdout), String::from_utf8_lossy(&r.stderr));
        let v: Value = serde_json::from_slice(&r.stdout).unwrap();
        let row = &v["verdicts"]["functions"][0];
        assert_eq!(row["asked"][0]["verdict"], "proved");
        if exit == 0 {
            assert_eq!(row["verdict"], "proved");
            let log = fs::read_to_string(out.join("blean.kernel.pair/kernels.log")).unwrap();
            for key in [
                "\"boxproof.Code.value_pair\" :",
                "\"boxproof.Cpp.under\" :",
                "\"boxproof.checked_exact_pair\" :",
                "axioms: none",
                "kernel: new",
                "kernel: proved",
            ] {
                assert!(log.contains(key), "missing {key}");
            }
        } else {
            assert_eq!(row["verdict"], "refuted");
            assert_eq!(row["asked"][1]["verdict"], "refuted");
            let claim = &v["definitions"]["blean.kernel.pair"]["claims"][1];
            assert_eq!(claim["theorem"], "boxproof.checked_counter_exact_pair");
            assert_eq!(claim["results"], serde_json::json!({"blood":"4294967296","specification":"2147483648"}));
        }
    };
    run("initial", false, 0);
    run("initial", true, 0);
    let file = dir.join("fast.h");
    let source = fs::read_to_string(&file).unwrap();
    let needle = "return (u64)row << 32 | sub;";
    assert_eq!(source.matches(needle).count(), 1, "PluPlu changed, review its new packing method");
    fs::write(file, source.replace(needle, "return (u64)row << 31 | sub;")).unwrap();
    run("changed", false, 1);
}
