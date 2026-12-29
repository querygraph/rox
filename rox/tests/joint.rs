//! End-to-end acceptance with a real Rat and installed engines. No engine
//! or Rat response is constructed here. Run the tests serially.
use live::{MIXED, Project, files};
use rox::rules::sha256;
use serde_json::{Value, json};
use std::{env, fs};

const SHIFT: &str = "bridge/under.cpp";

#[path = "unirox/live.rs"]
mod live;
#[path = "unirox/requests.rs"]
mod requests;
#[path = "unirox/translation.rs"]
mod translation;

#[test]
#[ignore = "needs Rat claims, Box, Blood, Lox, FTLC and both AnTT kernels"]
fn mixed_project() {
    let p = Project::new(MIXED);
    let original = files(&p.root);
    let output = p.dir.join("proofs");
    let rat = |op, overlay, exit| {
        let mut args = vec!["claims", op, "project", "--out", "proofs", "--json"];
        if overlay {
            args.extend(["--overlay", "edited"]);
        }
        p.command(&p.rat, &args, exit)
    };
    let direct = rat("check", false, 0);
    assert_eq!(direct["format"], "rat-claims-1");
    assert_eq!(direct["selection"], json!(["pair_checks", "pair_safe", "pair_post", "pair_is_under"]));
    let record = p.evidence();
    assert_eq!(direct["evidence"]["sha256"], sha256(&fs::read(output.join("evidence.json")).unwrap()));
    eprintln!("calls {}\ntools {}", record["calls"], record["tools"]);
    let saved = files(&p.dir.join("proofs"));
    let replayed = rat("replay", false, 0);
    assert_eq!(replayed["evidence"], direct["evidence"]);
    assert_eq!(replayed["selection"], direct["selection"]);
    let steps = replayed["claims"].as_array().unwrap();
    assert_eq!(steps.len(), 4);
    assert!(steps.iter().all(|c| c["run"] == "replayed"));
    assert_eq!(files(&output), saved);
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
    let refused = rat("replay", true, 2);
    assert_eq!(refused["selection"], direct["selection"]);
    assert_eq!(
        refused["claims"],
        json!([
            {"name":"pair_checks", "run":"not_run"},
            {"name":"pair_safe", "run":"not_run"},
            {"name":"pair_post", "run":"not_run"},
            {"name":"pair_is_under", "run":"stale"}
        ])
    );
    assert_eq!(files(&output), saved);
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
    let damaged = files(&output);
    let missing = p.request("replay", false, 2);
    assert_eq!(missing["format"], "rox-claims-error-1");
    assert!(missing["message"].as_str().unwrap().contains(artifact), "{missing}");
    assert_eq!(files(&output), damaged);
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
        let report = p.request(op, false, 2);
        assert_eq!(report["format"], "rox-claims-1", "{report}");
        assert_eq!(report["exit"], 2);
        assert_eq!(report["run"]["selection"], json!(["half_safe", "identity_safe"]));
        assert_eq!(report["coverage"]["proved"], 1);
        assert_eq!(report["coverage"]["unknown"], 1);
        let evidence = &report["evidence"];
        assert_eq!(evidence["claims"][0]["verdict"], "proved");
        assert_eq!(evidence["claims"][1]["verdict"], "unknown");
        assert_eq!(evidence["claims"][1]["checkers"], json!([]));
        assert!(report["statements"][1]["digest"].is_null());
        if let Some(saved) = record.replace(evidence.clone()) {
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
