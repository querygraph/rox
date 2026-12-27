//! What Rox asks Rattle to do, what it remembers of the answers, and how they compare with what was approved.

use crate::{Folder, no, problem, with_goal, yes};
use rox::approvals::{Review, compare, require_reviewed};
use rox::krate::find;
use rox::memory::{ANSWERS, remembered};
use rox::rattle::{Crates, Package, Place, Verdict, hurried, place, problems};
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

/// A crate that is only used was proved before, maybe in more time than a first try gets. The container may have lost it since.
#[test]
fn only_what_is_asked_about_is_hurried() {
    let low = Arc::new(Package { quick: 60, ..package("fn low() {}") });
    let mine = Arc::new(Package { quick: 60, uses: [("low".to_string(), low.clone())].into(), ..package("fn a() {}") });
    let mut made = Default::default();
    let mut tops = [("mine".to_string(), place("mine", &mine, &mut made).unwrap())].into();
    assert_eq!(made.len(), 2);
    assert_eq!(hurried(&tops), (vec![tops["mine"].hash.as_str()], 60));
    tops = [("low".to_string(), place("low", &low, &mut made).unwrap())].into();
    assert_eq!(hurried(&tops), (vec![tops["low"].hash.as_str()], 60));
    assert_eq!(hurried(&Default::default()), (vec![], 0));
}

/// Answers were once kept under the text of all of `rattle.rs`. Those still count, under the text that it had then.
#[test]
fn an_answer_from_before_is_found() {
    let (folder, one) = (Folder::default(), Arc::new(package("x")));
    let old = rox::rules::sha256(format!("1\n{}\n{}", one.digest(), include_str!("../../src/reader-1.txt")).as_bytes());
    folder.write(&format!("{old}.json"), &serde_json::to_string(&yes()).unwrap());
    let crates: Crates = [("a".to_string(), one)].into();
    let never = |_: &Crates| panic!("it was known");
    assert_eq!(remembered(&crates, &never, &folder.0, "1").unwrap()["a"], yes());
    assert_eq!(std::fs::read_dir(&folder.0).unwrap().count(), 2, "and it is kept under its new name too");
}

/// A change to `rattle.rs` no longer drops the answers, so someone has to say whether it should.
#[test]
fn a_change_to_the_reader_is_looked_at() {
    const SEEN: (u32, &str) = (1, "8f9426cb9f38d208b448d5dc83a7a16d344e6c9fbfc77869e8b94fb8a5d9d0df");
    let now = rox::rules::sha256(include_str!("../../src/rattle.rs").as_bytes());
    let why = "rattle.rs changed. If Rox now reads Rattle's reply in another way, or keeps something else of it, raise ANSWERS in memory.rs. \
               What Rox sends to Rattle needs nothing: it is part of the name of each answer. Then put the number and this hash here.";
    assert_eq!((ANSWERS, now.as_str()), SEEN, "{why}");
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

#[test]
fn a_required_review_covers_every_promise_and_nothing_else() {
    let folder = Folder::default();
    folder.write("Cargo.toml", "[package]\nname = \"example\"\nversion = \"1.0.0\"\nedition = \"2024\"\n");
    folder.write("src/lib.rs", "#[path = \"../extra.rs\"] mod extra;\n//@ ensures result == x\npub fn same(x: u8) -> u8 { x }\nfn plain() {}");
    folder.write("extra.rs", "//@ panics only when x == 0\n//@ ensures result == x\nfn same(x: u8) -> u8 { x }");
    folder.write("outside.rs", "fn same() {}");
    // A check of one file still reports promises in its other modules. The same function id occurs in two files.
    let of = Arc::new(find(&folder.0.join("src/lib.rs"), &Default::default()).unwrap());
    let build = |crates: &Crates| Ok(crates.keys().map(|name| (name.clone(), yes())).collect());
    let report = rox::check::check(of.clone(), &build, false, false).unwrap();
    assert!(report.refused.is_empty(), "{:?}", report.refused);
    assert!(serde_json::to_value(&report).unwrap().get("review").is_none());
    let rule = |file: &str| {
        let v = report.functions.iter().find(|v| of.from_home(&v.file) == file && v.id == "same").unwrap();
        json!({"file":file, "function":v.id, "digest":v.promise.as_ref().unwrap()["digest"]})
    };
    let (first, second) = (rule("src/lib.rs"), rule("extra.rs"));
    let review = |rules: Value| {
        let text = json!({"format":"approved-rules-1", "tool":"rox", "rules":rules}).to_string();
        let path = folder.write("rox-approvals.json", &text);
        let answer = require_reviewed(&path, &of, &report.functions);
        assert_eq!(std::fs::read_to_string(path).unwrap(), text);
        answer
    };
    let (found, full) = review(json!([first, second])).unwrap();
    assert_eq!(full, Review { promises: 2, approved: 2, complete: true });
    assert!(found.iter().all(|a| a.standing == "approved"));
    let (found, partial) = review(json!([first])).unwrap();
    assert_eq!(serde_json::to_value(partial).unwrap(), json!({"promises":2, "approved":1, "complete":false}));
    assert_eq!(serde_json::to_value(&found[1]).unwrap(), json!({"file":"extra.rs","function":"same","standing":"missing"}));
    let (found, empty) = review(json!([])).unwrap();
    assert_eq!(empty, Review { promises: 2, approved: 0, complete: false });
    assert_eq!(found.len(), 2);
    assert!(found.iter().all(|a| a.standing == "missing"));
    for (what, value, standing) in [("digest", "old", "changed"), ("function", "gone", "gone"), ("file", "outside.rs", "not checked")] {
        let mut stale = first.clone();
        stale[what] = json!(value);
        let rules = if what == "digest" { json!([stale, second]) } else { json!([stale, first, second]) };
        let (found, summary) = review(rules).unwrap();
        assert_eq!(found[0].standing, standing);
        assert!(!summary.complete);
    }
    assert!(review(json!([first, first])).is_err());
}

#[test]
fn a_required_review_cannot_pass_without_a_caller_facing_rule() {
    let folder = Folder::default();
    let file = folder.write("plain.rs", "pub fn plain() {}");
    let of = Arc::new(find(&file, &Default::default()).unwrap());
    let report = rox::check::Check::new(of.clone(), None).finished();
    let path = folder.write("rox-approvals.json", r#"{"format":"approved-rules-1","tool":"rox","rules":[]}"#);
    assert!(compare(&path, &of, |_, _| None).unwrap().is_empty());
    let (found, summary) = require_reviewed(&path, &of, &report.functions).unwrap();
    assert!(found.is_empty());
    assert_eq!(summary, Review { promises: 0, approved: 0, complete: false });
}

/// A crate whose marks failed brings the plain copy of what it uses, so no other may bring the marked copy of that.
#[test]
fn each_crate_comes_once() {
    let on = |text: &str, used: &Arc<Package>| Arc::new(Package { uses: [("c".to_string(), used.clone())].into(), ..package(text) });
    let (c, c_marked) = (Arc::new(package("c")), Arc::new(package("c marked")));
    let a = [on("a", &c), on("a marked", &c_marked)];
    let (b, b_failed) = ([on("b", &c), on("b marked", &c_marked)], [on("b", &c), on("b", &c)]);
    let chosen = |offers: &[(&str, &[Arc<Package>; 2])]| {
        let offers: Vec<_> = offers.iter().map(|(name, both)| (name.to_string(), (*both).clone())).collect();
        rox::agree::agreeing(&offers).iter().map(|p| p.files["lib.rt"].clone()).collect::<Vec<_>>()
    };
    assert_eq!(chosen(&[("a", &a), ("b", &b)]), ["a marked", "b marked"]);
    assert_eq!(chosen(&[("a", &a), ("b", &b_failed)]), ["a", "b"]);
    assert_eq!(chosen(&[("a", &a)]), ["a marked"]);
    // The same text in another place is the same copy.
    let again = [on("b", &Arc::new(package("c marked"))), on("b", &Arc::new(package("c marked")))];
    assert_eq!(chosen(&[("a", &a), ("b", &again)]), ["a marked", "b"]);
    // And a crate that is used directly counts as well.
    let direct = [c.clone(), c.clone()];
    assert_eq!(chosen(&[("a", &a), ("c", &direct)]), ["a", "c"]);
}

/// The causes of a run, with the most functions first, and without the names that make each cause one crate's.
#[test]
fn the_causes_of_a_run() {
    let line = |name: &str, functions: u32, stop: Value| json!({"name": name, "before": {"functions": functions}, "now": {"functions": functions, "never": 1}, "stop": stop});
    let needs = |crates: &str| json!(format!("a.rs:3 this needs {crates}, and Rox can't leave it out: a macro here writes items with it"));
    let all = [
        line("a", 10, needs("`serde` and `num-traits 0.2.19`")),
        line("b", 30, needs("`serde`")),
        line("c", 25, json!("lib.rs:9 nothing named `x` is in scope")),
        line("d", 7, Value::Null),
    ];
    let said = rox::ledger::causes(&all.iter().map(|l| l.to_string() + "\n").collect::<String>());
    let lines: Vec<&str> = said.lines().map(str::trim).collect();
    assert_eq!(lines[0], "4 crates. 1 have answers: 7 functions, 1 never panic, 0 may panic, 0 safe, 0 safe if.");
    assert_eq!(lines[1], "3 stopped, with 65 functions and no answer for any of them.");
    assert_eq!(lines[4], "40 in   2 (a, b): something here needs a crate without a verdict, and a macro here writes items with it");
    assert_eq!(lines[5], "25 in   1 (c): nothing named `..` is in scope");
    assert_eq!(lines[8..], ["40 in   2 wait for serde (a, b)", "10 in   1 wait for num_traits (a)"]);
}
