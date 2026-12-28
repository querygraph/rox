//! Replay the native word generator with the same Rats inputs as Cargo.
//! The Rat project is disposable. Contracts and proof preludes stay in Rats.
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::{collections::BTreeSet, fs, path::Path, process::Command};

const RATTLE: &str = "3237c1496bb7566637d2bacf51c67d8c984d4e56";
const RATS: &str = "4241c794a7a47012ce1758cffeaae2c4f7714269";

fn output(cmd: &mut Command) -> Result<Vec<u8>> {
    let r = cmd.output().with_context(|| format!("running {cmd:?}"))?;
    ensure!(r.status.success(), "{cmd:?}\n{}\n{}", String::from_utf8_lossy(&r.stderr), String::from_utf8_lossy(&r.stdout));
    Ok(r.stdout)
}

fn accepted(report: &Value) -> bool {
    let Some(packages) = report["packages"].as_array() else { return false };
    let names = packages.iter().filter(|p| p["proved"] == true && p["version"] == "0.1.0").filter_map(|p| p["name"].as_str()).collect::<BTreeSet<_>>();
    let expected = BTreeSet::from(["box_word", "rats_layout", "rats_script"]);
    report["format"] == "rat-prove-1"
        && report["rattle"] == RATTLE
        && rats_script::complete(expected.len() as u64, packages.len() as u64, names.len() as u64)
        && names == expected
}

#[test]
fn every_package_needs_its_own_result() {
    let packages = ["rats_layout", "rats_script", "box_word"].map(|name| serde_json::json!({"name":name,"version":"0.1.0","proved":true}));
    let mut report = serde_json::json!({"format":"rat-prove-1","rattle":RATTLE,"packages":packages});
    assert!(accepted(&report));
    report["packages"][2]["proved"] = false.into();
    assert!(!accepted(&report));
    report["packages"][2] = report["packages"][0].clone();
    assert!(!accepted(&report));
    report["packages"][2]["name"] = "other".into();
    assert!(!accepted(&report));
}

#[test]
#[ignore = "requires Git and Rat with a prepared offline Rattle toolchain"]
fn word_generator_with_locked_rats() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let host = String::from_utf8(output(Command::new("rustc").args(["--print", "host-tuple"]))?)?;
    let meta: Value = serde_json::from_slice(&output(Command::new(env!("CARGO")).args([
        "metadata",
        "--locked",
        "--offline",
        "--format-version=1",
        "--filter-platform",
        host.trim(),
    ]))?)?;
    let packages = meta["packages"].as_array().context("missing Cargo packages")?;
    let pin = format!("git+https://github.com/querygraph/rats?rev={RATS}#{RATS}");
    for name in ["layout", "script"] {
        let krate = format!("rats-{name}");
        let mut entries = packages.iter().filter(|p| p["name"] == krate);
        let pkg = entries.next().context("missing Rats dependency")?;
        ensure!(entries.next().is_none() && pkg["source"] == pin, "expected exactly one {krate} at {RATS}");
        let manifest = Path::new(pkg["manifest_path"].as_str().context("missing package path")?);
        let dir = manifest.parent().context("missing crate")?;
        let dest = root.join("rats").join(name);
        for file in ["rat.toml", "proofs/Lib.antt", "src/lib.rs", "Cargo.toml"] {
            let bytes = output(Command::new("git").current_dir(dir).args(["show", &format!("{RATS}:crates/{name}/{file}")]))?;
            ensure!(fs::read(dir.join(file))? == bytes, "{krate}/{file} differs from the pinned revision");
            let path = dest.join(file);
            fs::create_dir_all(path.parent().unwrap())?;
            fs::write(path, bytes)?;
        }
    }
    fs::create_dir(root.join("src"))?;
    fs::create_dir(root.join("proofs"))?;
    fs::copy(root.join("rats/layout/proofs/Lib.antt"), root.join("proofs/Lib.antt"))?;
    fs::write(root.join("src/word.rs"), include_bytes!("../src/word.rs"))?;
    fs::write(root.join("src/Bit.antt"), include_bytes!("../src/Bit.antt"))?;
    fs::write(
        root.join("rat.toml"),
        r#"[package]
name = "box_word"
version = "0.1.0"
root = "src/word.rs"

[dependencies]
rats_layout = { path = "rats/layout" }
rats_script = { path = "rats/script" }
"#,
    )?;
    output(Command::new("rat").current_dir(root).args(["--offline", "lock"]))?;
    let report: Value = serde_json::from_slice(&output(Command::new("rat").current_dir(root).args(["--offline", "prove", "--locked", "--json"]))?)?;
    ensure!(accepted(&report), "unexpected Rat result: {report}");
    println!("{report}");
    Ok(())
}
