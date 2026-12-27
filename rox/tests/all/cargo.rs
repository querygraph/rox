//! Crates that use other crates, as Cargo names them. This needs Cargo, and no network.

use crate::{Folder, no, panics, problem, safe, yes};
use rox::cargo::uses_others;
use rox::check::{check, digests};
use rox::file::outline;
use rox::krate::{Crate, Visible, find, find_own, lists, named};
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
    // Only the slow function of `low` goes, so `c` keeps its answer.
    assert_eq!(safe(&report), ["yes, if", "yes, if"]);
    let note =
        "Rattle needs too long for all of low 0.1.0. Rox left out 1 of its impls and functions, in `lib.rs`, with what needs them, and checked the rest.";
    assert!(report.notes.iter().any(|n| n == note), "{:?}", report.notes);
    // With nothing that can go, there is no verdict on it.
    package(&top, "low", "pub static SLOW: u8 = 1;\npub fn a() {}\n#[allow(non_snake_case)]\nmod slow {}", "");
    let report = check(Arc::new(find(&app, &Default::default()).unwrap()), &build, false, false).unwrap();
    assert_eq!(safe(&report), ["yes, if", "unknown"]);
    assert!(report.notes[0].starts_with("Rattle gives no verdict on low 0.1.0. Rattle needs more than 5 minutes"), "{}", report.notes[0]);
    // The project itself loses its slow function in the same way.
    package(&top, "low", "pub fn a() {}", "");
    let own = package(&top, "own", "pub fn slow() {}\npub fn d() {}", LOW);
    lock(&own);
    let report = check(Arc::new(find(&own, &Default::default()).unwrap()), &build, false, false).unwrap();
    assert_eq!(safe(&report), ["unknown", "yes, if"]);
    assert_eq!(report.functions[0].reasons[0].message, "this needs what Rattle needs too long for, or something here that does");
    assert!(report.notes.iter().any(|n| n.starts_with("Rattle needs too long for all of this crate. Rox left out 1 of")), "{:?}", report.notes);
    // And with nothing that can go, it has no other answer than that.
    let own = package(&top, "own", "pub static SLOW: u8 = 1;\n#[allow(non_snake_case)]\nmod slow {}", LOW);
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

/// A list of a file's functions is about the crate's own text, and an editor asks for it at every pause in typing. It names
/// the files that a check reads, and it reads no crate from elsewhere.
#[test]
fn a_list_of_functions_leaves_the_crates_from_elsewhere_unread() {
    let top = Folder::default();
    let sum = "ab".repeat(32);
    top.write("app/vendor/far/src/lib.rs", "pub fn a() {}");
    top.write("app/vendor/far/Cargo.toml", "[package]\nname = \"far\"\nversion = \"0.1.0\"\nedition = \"2021\"\n");
    top.write("app/vendor/far/.cargo-checksum.json", &format!("{{\"files\": {{}}, \"package\": \"{sum}\"}}"));
    top.write("app/.cargo/config.toml", "[source.crates-io]\nreplace-with = \"here\"\n[source.here]\ndirectory = \"vendor\"\n");
    package(&top, "low", "pub mod deep;\npub fn a() {}", "");
    top.write("low/src/deep.rs", "pub fn d() {}");
    package(&top, "middle", "pub fn a() {}", LOW);
    let app = package(&top, "app", "mod part;\npub fn a() {}\npub fn b() { far::a(); middle::a() }", "far = \"0.1\"\nmiddle = { path = \"../middle\" }");
    top.write("app/src/part.rs", "pub fn c() {}");
    lock(&app);
    let (whole, own) = (find(&app, &Default::default()).unwrap(), find_own(&app, &Default::default(), false).unwrap());
    let listed = |found: &Crate| ["lib.rs", "part.rs"].map(|name| outline(found, name).unwrap());
    assert_eq!(listed(&own), listed(&whole));
    assert_eq!(listed(&own)[0]["functions"].as_array().unwrap().len(), 2);
    let texts = |found: &Crate| found.texts().cloned().collect::<Vec<_>>();
    assert_eq!(texts(&own), texts(&whole), "a check reads other files than the list names");
    let names: Vec<String> = texts(&own).into_iter().map(|(name, _)| name).collect();
    for name in ["lib.rs", "part.rs", "../Cargo.toml", "../Cargo.lock", "../../middle/src/lib.rs", "../../low/Cargo.toml", "../../low/src/deep.rs"] {
        assert!(names.iter().any(|n| n == name), "{name} isn't in {names:?}");
    }
    assert!(!names.iter().any(|n| n.contains("far")), "{names:?}");
    let files_of_far = |found: &Crate| named(&found.closure(), "far", |c| &c.name).unwrap().files.len();
    assert_eq!((files_of_far(&whole), files_of_far(&own)), (1, 0));
    // An editor hands over the text of each file that the list named, by its whole path, and a check can tell if that list is old.
    let folder = whole.folder.clone();
    let mut shown: Visible = texts(&own).iter().map(|(name, text)| (folder.join(name).to_string_lossy().into_owned(), text.iter().collect())).collect();
    assert!(lists(&shown, &whole));
    let deep = shown.remove(&*folder.join("../../low/src/deep.rs").to_string_lossy()).expect("as the list named it");
    assert!(!lists(&shown, &whole), "a file of the crate that wasn't listed");
    shown.insert(folder.join("../../low/src/other.rs").to_string_lossy().into_owned(), deep);
    assert!(!lists(&shown, &whole), "as many files, and another one");
    assert!(!lists(&Visible::new(), &whole));
}

fn git(folder: &Path, words: &[&str]) {
    let quiet = ["-c", "user.name=rox", "-c", "user.email=rox@example.invalid", "-c", "commit.gpgsign=false"];
    assert!(Command::new("git").arg("-C").arg(folder).args(quiet).args(words).output().unwrap().status.success(), "git {words:?}");
}

/// A repository is copied whole, without what Git doesn't follow. Each crate of its workspace is checked where it lies, after those
/// that it uses, and one that gains nothing stays as its authors wrote it.
#[test]
fn a_repository_is_copied_with_the_crates_of_its_workspace() {
    let top = Folder::default();
    let repo = top.0.join("from");
    top.write("from/Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"2\"\n[workspace.package]\nlicense = \"MIT\"\n");
    let about = |name: &str, more: &str| format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\nlicense.workspace = true\n{more}");
    top.write("from/crates/upper/Cargo.toml", &about("upper", "[dependencies]\nlower = { path = \"../lower\" }\n"));
    top.write("from/crates/upper/src/lib.rs", "#![deny(missing_docs)]\n//! Upper.\n/// One more.\npub fn more(a: u8) -> u8 { lower::same(a) }\n");
    top.write("from/crates/lower/Cargo.toml", &about("lower", ""));
    top.write("from/crates/lower/src/lib.rs", "pub fn same(a: u8) -> u8 { a }\n");
    top.write("from/crates/tool/Cargo.toml", &about("tool", ""));
    top.write("from/crates/tool/src/main.rs", "fn main() {}\n");
    top.write("from/crates/closed/Cargo.toml", "[package]\nname = \"closed\"\nversion = \"0.1.0\"\nedition = \"2021\"\nlicense = \"LicenseRef-Mine\"\n");
    top.write("from/crates/closed/src/lib.rs", "pub fn kept() {}\n");
    top.write("from/.gitignore", "private.txt\n");
    top.write("from/private.txt", "not for others\n");
    top.write("from/README.md", "A repository.\n");
    lock(&repo);
    git(&repo, &["init", "--quiet"]);
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "--quiet", "-m", "first"]);
    git(&repo, &["remote", "add", "origin", "https://someone:secret@example.invalid/a/repo.git"]);

    let asked = Mutex::new(vec![]);
    let build = |crates: &Crates| {
        asked.lock().unwrap().extend(crates.keys().cloned());
        Ok(crates.keys().map(|name| (name.clone(), yes())).collect())
    };
    let told = Mutex::new(vec![]);
    let tell = |member: &rox::roxify::Member| told.lock().unwrap().push((member.path.clone(), member.made.as_ref().map(|_| ()).map_err(|why| why.clone())));
    let to = top.0.join("to");
    let made = rox::roxify::roxify_repo(&repo, &to, &build, rox::roxify::May::default(), &tell).unwrap_or_else(|stop| panic!("{}", stop.0));

    assert_eq!(made.origin.url, "https://example.invalid/a/repo.git");
    assert!(!made.origin.is_changed && made.origin.commit.len() == 40);
    let told = told.lock().unwrap().clone();
    let at = |path: &str| told.iter().position(|(name, _)| name == path).unwrap();
    assert!(at("crates/lower") < at("crates/upper"), "a crate comes after what it uses: {told:?}");
    assert_eq!(told[at("crates/tool")].1, Err("it has no library".to_string()));
    assert!(told[at("crates/closed")].1.as_ref().is_err_and(|why| why.contains("LicenseRef-Mine")));
    assert!(told[at("crates/upper")].1.is_ok() && told[at("crates/lower")].1.is_ok());

    // The same files, but for what Git doesn't follow and our two records.
    let names = |folder: &Path| {
        let mut found: Vec<String> = files(folder).into_iter().map(|(path, _)| path.strip_prefix(folder).unwrap().to_string_lossy().into_owned()).collect();
        found.retain(|name| !name.starts_with(".git/"));
        found.sort();
        found
    };
    let mut expected = names(&repo);
    expected.retain(|name| name != "private.txt");
    expected.extend(["ROXIFIED.md".to_string(), "roxified.json".to_string()]);
    expected.sort();
    assert_eq!(names(&to), expected);
    for name in ["crates/upper/src/lib.rs", "crates/lower/src/lib.rs", "Cargo.toml"] {
        assert_eq!(std::fs::read(to.join(name)).unwrap(), std::fs::read(repo.join(name)).unwrap(), "{name} gained nothing, so it is as it was");
    }
    let record = std::fs::read_to_string(to.join("ROXIFIED.md")).unwrap();
    assert!(record.contains("https://example.invalid/a/repo.git at commit") && !record.contains("secret"), "{record}");
    assert!(record.contains("| `crates/lower` | 1 | 1 | 1 | no |") && record.contains("- `crates/tool`: it has no library"), "{record}");
    let about: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(to.join("roxified.json")).unwrap()).unwrap();
    assert_eq!(about["format"], "roxified-repo-1");
    assert_eq!(about["crates"].as_array().unwrap().len(), 4);

    assert!(rox::roxify::roxify_repo(&repo, &to, &build, rox::roxify::May::default(), &tell).is_err(), "it never writes over a copy");
}

#[test]
fn the_order_of_a_workspace() {
    assert_eq!(rox::roxify::in_order(&[vec![1, 2], vec![2], vec![]]), [2, 1, 0]);
    assert_eq!(rox::roxify::in_order(&[vec![1], vec![0], vec![]]), [2, 0, 1], "a circle doesn't stop it");
    assert_eq!(rox::roxify::without_secrets("https://name:word@host/a.git"), "https://host/a.git");
    assert_eq!(rox::roxify::without_secrets("git@host:a/b.git"), "git@host:a/b.git");
    assert_eq!(rox::roxify::without_secrets("https://host/a@b.git"), "https://host/a@b.git");
}

/// A crate that takes Rattle too long loses only the function that makes it so, with what needs that.
#[test]
fn a_crate_that_is_too_slow_loses_only_a_part() {
    let top = Folder::default();
    package(&top, "low", "pub mod light;\npub mod other;\npub mod heavy;\npub fn a() {}", "");
    top.write("low/src/light.rs", "pub fn l() {}");
    top.write("low/src/other.rs", "pub mod deep;\npub fn o() {}");
    top.write("low/src/other/deep.rs", "pub fn p() {}");
    top.write("low/src/heavy.rs", "pub fn h() -> u32 { 123456 }");
    let app = package(&top, "app", "pub fn b() { low::a(); low::other::deep::p() }\npub fn c() -> u32 { low::heavy::h() }", LOW);
    let asked = std::sync::atomic::AtomicUsize::new(0);
    let build = |crates: &Crates| {
        asked.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let answer = |slow: bool| if slow { rox::rattle::Verdict { late: true, ..Default::default() }.explained() } else { yes() };
        Ok(crates.iter().map(|(name, each)| (name.clone(), answer(format!("{each:?}").contains("123456")))).collect())
    };
    lock(&app);
    let report = check(Arc::new(find(&app, &Default::default()).unwrap()), &build, false, false).unwrap();
    assert_eq!(safe(&report), ["yes, if", "unknown"], "{:?}", report.notes);
    let note =
        "Rattle needs too long for all of low 0.1.0. Rox left out 1 of its impls and functions, in `heavy.rs`, with what needs them, and checked the rest.";
    assert!(report.notes.iter().any(|n| n == note), "{:?}", report.notes);
    assert!(asked.load(std::sync::atomic::Ordering::Relaxed) < 12, "few questions for five functions");
}
