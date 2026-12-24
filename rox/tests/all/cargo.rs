//! Crates that use other crates, as Cargo names them. This needs Cargo, and no network.

use crate::{Folder, no, panics, problem, safe, yes};
use rox::cargo::uses_others;
use rox::check::{check, digests};
use rox::file::outline;
use rox::krate::{Crate, Visible, find, named};
use rox::rattle::{Crates, place};
use rox::source::get;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

fn package(top: &Folder, name: &str, code: &str, uses: &str) -> PathBuf {
    top.write(&format!("{name}/src/lib.rs"), code);
    let about = format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n[dependencies]\n{uses}\n");
    top.write(&format!("{name}/Cargo.toml"), &about).parent().unwrap().to_path_buf()
}

fn lock(folder: &Path) {
    assert!(Command::new("cargo").args(["generate-lockfile", "--offline", "--quiet"]).current_dir(folder).status().unwrap().success());
}

fn files(folder: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut found = vec![];
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() { found.extend(files(&path)) } else { found.push((path.clone(), std::fs::read(&path).unwrap())) }
    }
    found.sort();
    found
}

const LOW: &str = "low = { path = \"../low\" }";

#[test]
fn a_crate_that_two_others_use_is_there_once() {
    let top = Folder::default();
    package(&top, "low", "pub fn a() {}", "");
    package(&top, "left", "", LOW);
    package(&top, "right", "", LOW);
    let app = package(&top, "app", "", "left = { path = \"../left\" }\nright = { path = \"../right\" }");
    lock(&app);
    let before = files(&top.0);
    let found = find(&app, &Default::default()).unwrap();
    let low_of = |name: &str| get(&get(&found.uses, name).unwrap().uses, "low").unwrap().clone();
    assert!(Arc::ptr_eq(&low_of("left"), &low_of("right")));
    assert_eq!(files(&top.0), before);
    assert!(get(&found.beside, "../../low/src/lib.rs").is_some());
    assert!(outline(&found, "lib.rs").unwrap()["files"].as_array().unwrap().contains(&"../Cargo.lock".into()));

    let seen = Mutex::new(vec![]);
    let build = |crates: &Crates| {
        seen.lock().unwrap().push(crates.clone());
        Ok(crates.keys().map(|name| (name.clone(), yes())).collect())
    };
    let report = check(Arc::new(found), &build, false, false).unwrap();
    let seen = seen.into_inner().unwrap();
    assert_eq!(seen.iter().map(|each| each.len()).collect::<Vec<_>>(), [2, 4, 2], "the two in the middle share a build");
    let marked = seen[2].iter().find(|(name, _)| name.ends_with("_calm")).unwrap().1;
    let top = place("app", marked, &mut Default::default()).unwrap();
    let below = top.below();
    assert_eq!(below.iter().map(|each| each.name.as_str()).collect::<Vec<_>>(), ["low", "left", "right"]);
    let mut last: Vec<String> = below.iter().flat_map(|each| ["--contracts".to_string(), format!("work/{}/{}.contracts", each.hash, each.name)]).collect();
    last.push(format!("work/{}/app.theorem", top.hash));
    assert!(top.words("typing").unwrap().ends_with(&last));
    assert!(!top.words("theorem").unwrap().join(" ").contains("low.rti"), "a crate sees only those that it names");
    assert!(report.notes.contains(&"Checked together with left 0.1.0, low 0.1.0, right 0.1.0.".to_string()));
}

#[test]
fn what_needs_a_crate_that_rattle_refuses_is_left_out() {
    let top = Folder::default();
    package(&top, "low", "pub fn a() {}\nmake!(Odd);", "");
    let app = package(&top, "app", "pub fn b() {}\npub fn c() { low::a(1) }", LOW);
    let glob = package(&top, "glob", "use low::*;\npub fn b() {}", LOW);
    let build = |crates: &Crates| {
        let answer = |odd: bool| if odd { no(vec![problem("no such type", "src/lib.rs", 2, 7)]) } else { yes() };
        Ok(crates.iter().map(|(name, each)| (name.clone(), answer(format!("{each:?}").contains("Odd")))).collect())
    };
    let run = |folder: &Path| {
        lock(folder);
        check(Arc::new(find(folder, &Default::default()).unwrap()), &build, false, false).unwrap()
    };
    let report = run(&app);
    assert_eq!((safe(&report), panics(&report)), (vec!["yes, if", "unknown"], vec!["never", "unknown"]));
    let notes = ["Rattle gives no verdict on low 0.1.0. lib.rs line 2: no such type.", "Rox left out what needs `low`, and checked the rest."];
    assert_eq!(report.notes[..2], notes);
    let report = run(&glob);
    assert_eq!(safe(&report), ["yes"]);
    // Rox can't see what `paste!` makes.
    std::fs::write(top.0.join("low/src/lib.rs"), "pub fn a() {}\npaste!(Odd);").unwrap();
    assert!(run(&glob).refused[0].message.contains("could bring in any name"));
}

/// One crate that takes Rattle too long doesn't cost the project its answer.
#[test]
fn what_needs_a_crate_that_is_too_slow_is_left_out() {
    let top = Folder::default();
    package(&top, "low", "pub fn a() {}\npub fn slow() {}", "");
    let app = package(&top, "app", "pub fn b() {}\npub fn c() { low::a() }", LOW);
    let build = |crates: &Crates| {
        let answer = |slow: bool| if slow { rox::rattle::Verdict { late: true, ..Default::default() }.explained() } else { yes() };
        Ok(crates.iter().map(|(name, each)| (name.clone(), answer(format!("{each:?}").contains("slow")))).collect())
    };
    lock(&app);
    let report = check(Arc::new(find(&app, &Default::default()).unwrap()), &build, false, false).unwrap();
    assert_eq!(safe(&report), ["yes, if", "unknown"]);
    assert!(report.notes[0].starts_with("Rattle gives no verdict on low 0.1.0. Rattle needs more than 5 minutes"), "{}", report.notes[0]);
    // The project itself has no other answer than that.
    package(&top, "low", "pub fn a() {}", "");
    let own = package(&top, "own", "pub fn slow() {}", LOW);
    lock(&own);
    assert_eq!(check(Arc::new(find(&own, &Default::default()).unwrap()), &build, false, false).unwrap_err().0, rox::rattle::late());
}

/// Rattle reads most of `low`, and `app` keeps what doesn't need the rest.
#[test]
fn a_crate_that_lost_an_item_is_still_there() {
    let top = Folder::default();
    package(&top, "low", "pub fn a(x: Odd) {}\npub fn b() {}", "");
    let app = package(&top, "app", "pub fn c() { low::b() }\npub fn d() { low::a(1) }", LOW);
    let build = |crates: &Crates| {
        let answer = |odd: bool| if odd { no(vec![problem("no such type", "src/lib.rs", 1, 13)]) } else { yes() };
        Ok(crates.iter().map(|(name, each)| (name.clone(), answer(format!("{each:?}").contains("Odd")))).collect())
    };
    lock(&app);
    let report = check(Arc::new(find(&app, &Default::default()).unwrap()), &build, false, false).unwrap();
    assert_eq!((safe(&report), panics(&report)), (vec!["yes, if", "unknown"], vec!["never", "unknown"]));
    assert_eq!(report.notes[0], "Rox left out what needs what was left out of `low 0.1.0`, and checked the rest.");
}

#[test]
fn what_is_refused() {
    let top = Folder::default();
    package(&top, "low", "", "");
    let app = package(&top, "app", "", LOW);
    let before = files(&top.0);
    assert!(find(&app, &Default::default()).unwrap_err().0.contains("cargo fetch"));
    assert_eq!(files(&top.0), before, "Rox wrote a lock file");
    lock(&app);
    let shown = Visible::from([(app.join("Cargo.toml").to_str().unwrap().to_string(), "[package]\nname = \"app\"".to_string())]);
    assert!(find(&app, &shown).unwrap_err().0.contains("Save Cargo.toml first"));
}

#[test]
fn an_optional_crate_counts_only_if_it_is_on() {
    let with = |manifest: &str, features: &[&str]| uses_others(&manifest.parse().unwrap(), &features.iter().map(|f| f.to_string()).collect::<Vec<_>>());
    let manifest = "[dependencies]\na = { optional = true }\n[features]\nx = [\"dep:a\"]";
    assert_eq!([with(manifest, &[]), with(manifest, &["x"]), with(manifest, &["a"])], [false, true, true]);
    assert!(with("[target.'cfg(unix)'.dependencies]\nb = \"1\"", &[]));
}

/// Two versions of a crate go to Rattle under two names, and the code that uses them keeps its own.
#[test]
fn two_versions_and_a_name_of_our_own() {
    let top = Folder::default();
    package(&top, "low", "pub fn a() {}", "");
    package(&top, "low2", "pub fn a() {}", "");
    let about = top.0.join("low2/Cargo.toml");
    let newer = std::fs::read_to_string(&about).unwrap().replace("low2", "low").replace("0.1.0", "2.0.0-beta");
    std::fs::write(about, newer).unwrap();
    let uses = "low = { path = \"../low\" }\nother = { path = \"../low2\", package = \"low\" }";
    let app = package(&top, "app", "//! As in `extern crate other;`.\npub fn b() { low::a(); other::a() }", uses);
    let older = package(&top, "older", "extern crate other;\npub fn b() { low::a(); other::a() }", uses);
    for (folder, said) in
        [(&app, "other::a() }\n#[allow(unused_extern_crates)]\nextern crate low_2_0_0_beta as other;\n"), (&older, "extern crate low_2_0_0_beta as other;\n")]
    {
        lock(folder);
        let seen = std::sync::Mutex::new(vec![]);
        let build = |crates: &Crates| {
            seen.lock().unwrap().extend(crates.values().cloned());
            Ok(crates.keys().map(|name| (name.clone(), yes())).collect())
        };
        let report = check(Arc::new(find(folder, &Default::default()).unwrap()), &build, false, false).unwrap();
        assert_eq!((safe(&report), panics(&report)), (vec!["yes"], vec!["never"]));
        let seen = seen.into_inner().unwrap();
        let last = seen.iter().filter(|each| each.uses.len() == 2).collect::<Vec<_>>();
        assert!(!last.is_empty() && last.iter().all(|each| each.files.values().any(|text| text.contains(said))), "{last:?}");
        assert_eq!([&last[0].uses["low"].called, &last[0].uses["other"].called], ["low", "low_2_0_0_beta"]);
    }
}

/// `A` loses `Default`, and with that what `low` gives every type that has it.
#[test]
fn what_another_crate_gave_a_type() {
    let top = Folder::default();
    package(&top, "low", "pub trait Via { fn k(&self) {} }\nimpl<T: Default> Via for T {}\nimpl<T> Via for &T {}", "");
    let code = "use low::Via;\npub struct A;\nimpl Default for A { type Odd; }\npub fn g(r: &A) { r.k() }\npub fn h(r: &A) { r.m() }";
    let app = package(&top, "app", code, LOW);
    let build = |crates: &Crates| {
        let answer = |odd: bool| if odd { no(vec![problem("no such type", "src/lib.rs", 3, 27)]) } else { yes() };
        Ok(crates.iter().map(|(name, each)| (name.clone(), answer(format!("{each:?}").contains("Odd")))).collect())
    };
    lock(&app);
    let report = check(Arc::new(find(&app, &Default::default()).unwrap()), &build, false, false).unwrap();
    let of = |name: &str| report.functions.iter().find(|f| f.id == name).map(|f| f.safe).unwrap();
    assert_eq!((of("g"), of("h")), ("unknown", "yes, if"));
}

#[test]
fn a_crate_can_be_named_and_is_as_the_project_uses_it() {
    let top = Folder::default();
    let low =
        package(&top, "low", "#[cfg(feature = \"more\")] pub fn more() {} pub fn a() {}", "[features]\nmore = []\n[dev-dependencies]\nisnt-there = \"9\"");
    let about = std::fs::read(low.join("Cargo.toml")).unwrap();
    let app = package(&top, "app", "", "low = { path = \"../low\", features = [\"more\"] }");
    lock(&app);
    let found = find(&app, &Default::default()).unwrap();
    let all = found.closure();
    let of = named(&all, "low", |c| &c.name).unwrap();
    assert!(Arc::ptr_eq(of, named(&all, "low@0.1.0", |c| &c.name).unwrap()));
    assert!(named(&all, "lo", |c| &c.name).is_err_and(|why| why.0.contains("doesn't use a crate `lo`")));
    assert_eq!(of.features, ["more"]);

    let report = check(of.clone(), &|crates: &Crates| Ok(crates.keys().map(|name| (name.clone(), yes())).collect()), false, false).unwrap();
    assert_eq!(report.functions.len(), 2);
    let own = digests(of.texts());
    assert!(own.len() == 2 && own.contains_key("lib.rs"), "{own:?}");
    assert_eq!(report.sources, own);
    assert_eq!(own["../Cargo.toml"], rox::rules::sha256(&about), "the author's file as it is, though a crate that its tests need isn't there");
    let beside: Vec<&str> = found.beside_only(of).map(|(name, _)| name.as_str()).collect();
    assert!(beside.contains(&"../Cargo.toml") && beside.contains(&"../Cargo.lock"), "{beside:?}");
    assert!(!beside.iter().any(|name| name.contains("low")), "{beside:?}");
}

/// Answers can hold only with a changed copy of another crate, so a report lists what the checked one uses.
#[test]
fn a_report_lists_the_crates_below() {
    let top = Folder::default();
    let sum = "ab".repeat(32);
    top.write("app/vendor/far/src/lib.rs", "pub fn a() {}");
    top.write("app/vendor/far/Cargo.toml", "[package]\nname = \"far\"\nversion = \"0.1.0\"\nedition = \"2021\"\n");
    top.write("app/vendor/far/.cargo-checksum.json", &format!("{{\"files\": {{}}, \"package\": \"{sum}\"}}"));
    top.write("app/.cargo/config.toml", "[source.crates-io]\nreplace-with = \"here\"\n[source.here]\ndirectory = \"vendor\"\n");
    package(&top, "low", "pub fn a() {}", "");
    top.write("low/ROXIFIED.md", "");
    package(&top, "middle", "pub fn a() {}", LOW);
    let app = package(&top, "app", "pub fn a() {}", "far = \"0.1\"\nmiddle = { path = \"../middle\" }");
    lock(&app);
    let found = Arc::new(find(&app, &Default::default()).unwrap());
    let uses = |of: &Arc<Crate>| {
        let build = |crates: &Crates| Ok(crates.keys().map(|name| (name.clone(), yes())).collect());
        let report = serde_json::to_value(check(of.clone(), &build, false, false).unwrap()).unwrap();
        report["uses"].clone()
    };
    let low = json!({"name": "low", "version": "0.1.0", "source": "path", "changed": true});
    let far = json!({"name": "far", "version": "0.1.0", "source": "crates.io", "changed": false, "checksum": sum});
    let middle = json!({"name": "middle", "version": "0.1.0", "source": "path", "changed": false});
    assert_eq!(uses(&found), json!([far, low, middle]));
    let all = found.closure();
    assert_eq!(uses(named(&all, "middle", |c| &c.name).unwrap()), json!([low]), "only its own, and not the project's");
    assert_eq!(uses(named(&all, "low", |c| &c.name).unwrap()), json!([]));
}
