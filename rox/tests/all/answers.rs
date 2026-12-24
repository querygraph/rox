//! What Rox asks Rattle to do, what it remembers of the answers, and how they compare with what was approved.

use crate::{Folder, no, problem, with_goal, yes};
use rox::approvals::compare;
use rox::krate::find;
use rox::memory::remembered;
use rox::rattle::{Crates, Package, Place, Verdict, place, problems};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

fn package(text: &str) -> Package {
    let files = [("lib.rt".to_string(), text.to_string())].into();
    Package { root: "lib.rt".to_string(), files, edition: "2024".to_string(), ..Package::default() }
}

fn placed(package: Package) -> Arc<Place> {
    place("mine", &Arc::new(package), &mut Default::default()).unwrap()
}

#[test]
fn every_word_of_the_sample_is_replaced() {
    let one = placed(Package { invariants: "x".to_string(), ..package("fn a() {}") });
    for step in ["interface", "contracts", "theorem", "typing"] {
        assert!(!one.words(step).unwrap().join(" ").contains(grotto_prover::told("sample")));
    }
}

#[test]
fn a_place_changes_with_all_that_goes_in() {
    let (mine, low, other) = (package("fn a() {}"), package(""), package(" "));
    let uses = |each: Package| [("low".to_string(), Arc::new(each))].into();
    let mut found: Vec<String> = [
        mine.clone(),
        package("fn b() {}"),
        Package { edition: "2018".to_string(), ..mine.clone() },
        Package { features: vec!["a".to_string()], ..mine.clone() },
        Package { invariants: "x".to_string(), ..mine.clone() },
        Package { const_eval: true, ..mine.clone() },
        Package { uses: uses(low), ..mine.clone() },
        Package { uses: uses(other), ..mine.clone() },
        Package { called: "other".to_string(), ..mine.clone() },
    ]
    .map(|p| placed(p).hash.clone())
    .to_vec();
    assert_eq!(found[0], placed(mine).hash);
    found.sort();
    found.dedup();
    assert_eq!(found.len(), 9);
}

#[test]
fn only_constants_need_the_codegen_interfaces() {
    let needs = |const_eval| placed(Package { const_eval, ..package("") }).words("theorem").unwrap().contains(&"--codegen-interface".to_string());
    assert_eq!([needs(false), needs(true)], [false, true]);
}

#[test]
fn errors_of_another_crate_are_not_ours() {
    let log = "error: `a` has goals that its tactic doesn't prove\n  --> work/abc/src/lib.rs:3:4\n   goal a-requires, line 5 : p\n   by hand b : q\nerror: odd\n --> work/xyz/src/lib.rs:1:1\n   goal c : r\n";
    let found = problems(&format!("{log}{log}"), "abc");
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].file.as_str(), found[0].line, found[0].column), ("src/lib.rs", 3, 4));
    assert_eq!(found[0].goals.iter().map(|g| (g.name.as_str(), g.line)).collect::<Vec<_>>(), [("a-requires", 5), ("b", 3)]);
}

/// Asks about texts, each with the answer that Rattle would give and its version. Gives the answers, and what Rattle was asked.
fn asked(all: &[(&str, Verdict, &str)]) -> (Vec<Verdict>, Vec<String>) {
    let (folder, seen) = (Folder::default(), Mutex::new(vec![]));
    let one = |(text, answer, version): &(&str, Verdict, &str)| {
        let build = |crates: &Crates| {
            seen.lock().unwrap().push(text.to_string());
            Ok(crates.keys().map(|name| (name.clone(), answer.clone())).collect())
        };
        remembered(&[("a".to_string(), Arc::new(package(text)))].into(), &build, &folder.0, version).unwrap()["a"].clone()
    };
    let found = all.iter().map(one).collect();
    (found, seen.into_inner().unwrap())
}

#[test]
fn what_is_remembered() {
    let failure = no(vec![with_goal(problem("m", "src/lib.rt", 1, 2), "g", 1, "t")]);
    let (found, seen) = asked(&[("x", failure.clone(), "1"), ("x", yes(), "1"), ("y", yes(), "1")]);
    assert_eq!((found, seen), (vec![failure.clone(), failure, yes()], vec!["x".to_string(), "y".to_string()]));
    assert_eq!(asked(&[("x", yes(), "1"), ("x", yes(), "2")]).1.len(), 2, "another Rattle is asked again");
    let nowhere = [("x", no(vec![]), "1"), ("x", no(vec![problem("crash", "", 0, 0)]), "1"), ("x", yes(), "1")];
    assert_eq!(asked(&nowhere).1.len(), 3, "a failure without a place is asked again");
    let after = |minutes: u32| Verdict { late: true, minutes, ..Verdict::default() }.explained();
    let late = after(5);
    let (found, seen) = asked(&[("x", late.clone(), "1"), ("x", yes(), "1")]);
    assert_eq!((&found[1], seen.len()), (&late, 1), "one that took too long isn't asked again at once");
    assert_eq!(asked(&[("x", after(4), "1"), ("x", yes(), "1")]).1.len(), 2, "but it is, if it may take longer now");
}

/// Another tool that keeps approved rules reads the same cases.
#[test]
fn approved_rules() {
    let all: Value = serde_json::from_str(include_str!("../../../editors/core/test/cases/approved-rules-1.json")).unwrap();
    let folder = Folder::default();
    folder.write("src/lib.rs", "mod a;");
    folder.write("src/a.rs", "");
    all["other"].as_array().unwrap().iter().for_each(|name| drop(folder.write(&name.as_str().unwrap().replace(".x", ".rs"), "")));
    let of = find(&folder.0, &Default::default()).unwrap();
    for case in all["cases"].as_array().unwrap() {
        let or = |key: &str, usual: &str| case.get(key).cloned().unwrap_or(json!(usual));
        let approved = json!({"format": or("format", "approved-rules-1"), "tool": or("tool", "rox"), "rules": case["rules"]});
        let path = folder.write("rox-approvals.json", &approved.to_string().replace(".x\"", ".rs\""));
        let digest = |file: &str, id: &str| all["now"][format!("src/{}", file.replace(".rs", ".x"))][id].as_str().map(str::to_string);
        let found = compare(&path, &of, digest).ok().map(|found| found.iter().map(|each| json!(each.standing)).collect::<Vec<_>>());
        assert_eq!(found, case["standings"].as_array().cloned(), "{}", case["why"]);
        assert_eq!(found.is_none(), case.get("refused").is_some(), "{}", case["why"]);
    }
}
