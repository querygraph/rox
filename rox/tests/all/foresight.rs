//! Guessing the next rounds saves builds, and changes no answer.

use crate::{Folder, no, one_file, problem, with_goal, yes};
use rox::check::check_again;
use rox::foresight::calls;
use rox::rattle::{Crates, GUESS, Package, Verdict};
use rox::{Unavailable, memory};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

/// Each function calls the one above, so each round takes back one promise. One whose body is `0` keeps it, and `bad` can't be read.
fn stand_in(package: &Package) -> Verdict {
    let Some(text) = package.files.get("lib.rt") else {
        let bad = package.files["file.rs"].lines().position(|line| line.contains("bad"));
        return bad.map_or(yes(), |i| no(vec![problem("no such thing", "src/file.rs", i + 1, 22)]));
    };
    let lines: Vec<&str> = text.lines().collect();
    let promises = |i: usize| lines[i].contains("#[never_panics]");
    for i in 0..lines.len() {
        let calls = lines[i].contains("above") && i > 0 && !promises(i - 1) && !lines[i - 1].contains("loop {}");
        if promises(i) && (lines[i].contains("a - 1") || calls) {
            let place = problem("goals", "src/lib.rt", i + 1, lines[i].find("fn ").unwrap() + 1);
            return no(vec![with_goal(place, "sub-allowed", i + 1, "(args.a < 1) → (p)")]);
        }
    }
    yes()
}

const CHAIN: &str = "fn a(a: u8) -> u8 { a - 1 }\nfn b(a: u8) -> u8 { above(a) }\nfn c(a: u8) -> u8 { above(a) }\nfn d(a: u8) -> u8 { above(a) }\nfn e() {}\n";

/// The report as JSON, and how many builds it took.
fn told(text: &str, past: Option<&Path>, answer: impl Fn(&Crates) -> Result<(), Unavailable> + Sync) -> (String, usize) {
    let builds = AtomicUsize::new(0);
    let build = |crates: &Crates| {
        answer(crates)?;
        builds.fetch_add(1, Relaxed);
        Ok(crates.iter().map(|(name, package)| (name.clone(), stand_in(package))).collect())
    };
    let report = check_again(Arc::new(one_file("/x", text)), &build, false, false, past).unwrap();
    (serde_json::to_string(&report).unwrap(), builds.into_inner())
}

#[test]
fn the_same_answers_from_fewer_builds() {
    let folder = Folder::default();
    let (past, fine) = (Some(folder.0.as_path()), |_: &Crates| Ok(()));
    let edits = [
        (CHAIN.to_string(), 5),
        (CHAIN.replace("fn e() {}", "fn e() { }"), 1),
        // Everything moves down, and one more function breaks its promise at the end of the chain.
        (format!("// more\n\n{}", CHAIN.replace("fn e() {}", "fn e(a: u8) -> u8 { above(a) }")), 2),
        // The first is mended, so nothing that we expect comes true.
        (CHAIN.replace("a - 1", "0"), 1),
        (CHAIN.replace("a - 1", "0"), 1),
        (CHAIN.replace("fn c(a: u8) -> u8 { above(a) }", "fn c(a: u8) -> u8 { bad(a) }"), 4),
        (CHAIN.replace("fn c(a: u8) -> u8 { above(a) }", "fn c(a: u8) -> u8 {  bad(a) }"), 1),
    ];
    for (text, most) in edits {
        let ((alone, rounds), (guided, builds)) = (told(&text, None, fine), told(&text, past, fine));
        assert_eq!(alone, guided, "{text}");
        assert!(builds <= most && builds <= rounds, "{builds} builds and {rounds} rounds for {text}");
    }
}

#[test]
fn a_guess_that_goes_wrong_costs_only_time() {
    let folder = Folder::default();
    let fine = |_: &Crates| Ok(());
    told(CHAIN, Some(&folder.0), fine);
    let kept = std::fs::read_dir(&folder.0).unwrap().next().unwrap().unwrap().path();
    let edited = CHAIN.replace("fn e() {}", "fn e() { }");
    // What no text could have, and what isn't ours at all.
    let odd = r#"[{"open":[["file.rs","z"],["no.rs","a"]],"dropped":[[["file.rs","a"],9]],"partial":[["file.rs",7]],"aside":[["file.rs","e"]],"plain":["file.rs","x"],"each_type":true}]"#;
    for bytes in [odd, "{", "[1]", ""] {
        std::fs::write(&kept, bytes).unwrap();
        assert_eq!(told(&edited, Some(&folder.0), fine).0, told(&edited, None, fine).0);
    }
    // A build that fails with a guess in it is asked again without.
    let failed = AtomicUsize::new(0);
    let build = |crates: &Crates| {
        if crates.keys().any(|name| name.contains(GUESS)) {
            failed.fetch_add(1, Relaxed);
            return Err(Unavailable("the prover stopped".to_string()));
        }
        Ok(crates.iter().map(|(name, package)| (name.clone(), stand_in(package))).collect())
    };
    let answers = Folder::default();
    let kept_answers = |crates: &Crates| memory::remembered(crates, &build, &answers.0, "1");
    let report = check_again(Arc::new(one_file("/x", &edited)), &kept_answers, false, false, Some(&folder.0)).unwrap();
    assert_eq!(serde_json::to_string(&report).unwrap(), told(&edited, None, fine).0);
    assert!(failed.into_inner() > 0);
}

#[test]
fn nobody_waits_for_a_guess_alone() {
    let (folder, asked) = (Folder::default(), Mutex::new(vec![]));
    let build = |crates: &Crates| {
        asked.lock().unwrap().push(crates.len());
        Ok(crates.keys().map(|name| (name.clone(), yes())).collect())
    };
    let package = |text: &str| Arc::new(Package { files: [("lib.rt".to_string(), text.to_string())].into(), ..Package::default() });
    let first = Crates::from([("c".to_string(), package("one"))]);
    memory::remembered(&first, &build, &folder.0, "1").unwrap();
    let both = Crates::from([("c".to_string(), package("one")), (format!("c{GUESS}0"), package("two"))]);
    assert_eq!(memory::remembered(&both, &build, &folder.0, "1").unwrap().len(), 1);
    assert_eq!(*asked.lock().unwrap(), [1]);
}

#[test]
fn calls_are_read_from_the_code() {
    let code = "impl P { fn all(&self) { one(); a::two(1); self.three(); Self::four(); Q::five(); x.six(); self.y.seven::<u8>(); fn nine() {} <T as U>::ten(); let z = eight; } }";
    let text: Vec<char> = code.chars().collect();
    let found = calls(&text, &rox::source::functions(&text)[0]);
    let shown: Vec<String> = found.iter().map(|c| format!("{}{}.{}", if c.method { "?" } else { "" }, c.of, c.name)).collect();
    assert_eq!(shown, [".one", ".two", "P.three", "P.four", "Q.five", "?.six", "?.seven", "?.ten"]);
}

/// On a first check, nothing says what comes next but the code.
#[test]
fn a_first_check_foresees_the_callers() {
    let fine = |_: &Crates| Ok(());
    let code = "fn a(a: u8) -> u8 { a - 1 }\nfn b(x: u8) -> u8 { a(x) /* above */ }\nfn c(a: u8) -> u8 { b(a) /* above */ }\nfn d(a: u8) -> u8 { c(a) /* above */ }\nfn e() {}\n";
    let code = code.replace("/* above */", "+ above(0)");
    let (alone, rounds) = told(&code, None, fine);
    let (guided, builds) = told(&code, Some(&Folder::default().0), fine);
    assert_eq!((alone == guided, rounds, builds), (true, 5, 2));
}
