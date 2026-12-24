//! The loop that takes promises back, against a stand-in for Rattle.

use crate::{no, one_file, panics, problem, report, safe, with_goal, yes};
use rox::check::check;
use rox::rattle::{Crates, Package, Verdict};
use rox::{Unavailable, rounds};
use std::sync::{Arc, Mutex};

const FILE: &str = "fn low(a: u8) -> u8 { a - 1 }\nfn high(a: u8) -> u8 { low(a) }\nfn fine() {}\n";

/// `low` always panics, and `high` only fails once `low` admits it.
fn stand_in(text: &str) -> Verdict {
    let lines: Vec<&str> = text.split('\n').collect();
    if lines[0].contains("#[never_panics]") {
        let at = lines[0].find("fn").unwrap() + 1;
        return no(vec![with_goal(problem("`low` has goals", "src/lib.rt", 1, at), "sub-allowed", 1, "(args.a < 1) → (p)")]);
    }
    if lines.len() > 1 && lines[1].contains("#[never_panics]") {
        return no(vec![with_goal(problem("`high` has goals", "src/lib.rt", 2, 17), "low-allowed", 2, "(low-panics_only_if this-call args.a) → (p)")]);
    }
    yes()
}

#[test]
fn callers_of_a_function_that_may_panic() {
    let report = report(FILE, false, |_| yes(), stand_in);
    assert_eq!(panics(&report), ["may", "may", "never"]);
    let reasons: Vec<(usize, &str)> = report.functions.iter().flat_map(|v| &v.reasons).map(|r| (r.line, r.message.as_str())).collect();
    assert_eq!(reasons, [(1, "the subtraction may go below zero, when `a < 1`"), (2, "calls `low`, which may panic")]);
    assert_eq!(report.builds, 3);
}

#[test]
fn nothing_is_claimed_without_a_verdict() {
    let broken = report(FILE, false, |_| yes(), |_| no(vec![problem("internal error", "", 2, 1)]));
    assert_eq!(panics(&broken), ["unknown"; 3]);
    let goal = with_goal(problem("`low` has goals", "src/file.rs", 1, 1), "get_unchecked-requires", 1, "p");
    let unsafe_one = report(FILE, false, |_| no(vec![goal.clone()]), stand_in);
    assert_eq!((safe(&unsafe_one), panics(&unsafe_one)), (vec!["no", "unknown", "unknown"], vec!["unknown"; 3]));
}

#[test]
fn a_derive_that_may_panic_costs_no_function_its_mark() {
    let answer = |text: &str| {
        if text.contains("#[partial] pub struct") {
            return yes();
        }
        no(vec![with_goal(problem("`T-impl-Clone-clone` has goals", "src/lib.rt", 2, 1), "add-allowed", 2, "p")])
    };
    let report = report("\n#[derive(Clone)] #[repr(C)] pub struct T(u8);\nstruct U;\nfn f() {}\n", false, |_| yes(), answer);
    assert_eq!((panics(&report), report.builds), (vec!["never"], 2));
}

/// Neither of the first two takes a mark, so the crate's has to go, and the third type gets its own.
#[test]
fn types_that_hold_themselves_and_have_no_derive() {
    let answer = |text: &str| {
        if text.contains("#![total(derives)]") {
            return no([2, 3].map(|line| problem("it needs a size", "src/lib.rt", line, 1)).to_vec());
        }
        Verdict { proved: text.contains("#[never_panics] struct V") && !text.contains("] struct T"), problems: vec![], ..Verdict::default() }
    };
    let code = "\nstruct T(Option<Box<T>>);\nstruct U(Option<Box<U>>);\n\n\n\n\n#[derive(Clone)] struct V;\nfn f() {}\n";
    let report = report(code, false, |_| yes(), answer);
    assert_eq!((panics(&report), report.builds), (vec!["never"], 2));
}

#[test]
fn a_function_that_cannot_be_marked_costs_only_itself() {
    let answer = |text: &str| if text.contains("#[never_panics] fn f") { no(vec![problem("no", "src/lib.rt", 2, 20)]) } else { yes() };
    assert_eq!(panics(&report("\nfn f() {}\nfn g() {}\n", false, |_| yes(), answer)), ["unknown", "never"]);
}

const ENDS: &str = "fn slow() {}\nfn calls() { slow() }\nfn fine() {}\nfn may(a: u8) -> u8 { a - 1 }\n";

fn stand_in_for_ends(text: &str) -> Verdict {
    if text.contains("#[never_panics] fn may") {
        return no(vec![with_goal(problem("goals", "src/lib.rt", 4, 30), "sub-allowed", 4, "(args.a < 1) → (p)")]);
    }
    for (i, (name, line)) in ["slow", "calls"].iter().zip(text.split('\n')).enumerate() {
        if line.contains("#[total]") {
            let place = problem("goals", "src/lib.rt", i + 1, line.find("fn ").unwrap() + 1);
            return no(vec![with_goal(place, &format!("{name}-ends"), i + 1, "p → (slow-total_if x)")]);
        }
    }
    yes()
}

#[test]
fn a_caller_of_one_that_may_not_end() {
    let asked = report(ENDS, true, |_| yes(), stand_in_for_ends);
    assert_eq!(asked.functions.iter().map(|v| v.ends).collect::<Vec<_>>(), ["no", "no", "yes", "unknown"]);
    assert_eq!(panics(&asked), ["never", "never", "never", "may"]);
    assert_eq!(asked.functions[1].reasons[0].message, "may not end: calls `slow`, which may not end");
    let not_asked = report(ENDS, false, |_| yes(), stand_in_for_ends);
    assert!(not_asked.functions.iter().all(|v| v.ends == "not asked"));
}

#[test]
fn the_rest_is_checked_and_says_what_it_assumes() {
    let seen = Mutex::new(String::new());
    let plain = |text: &str| {
        if text.contains("strange") {
            no(vec![problem("no such macro", "src/file.rs", 1, 18)])
        } else if text.contains("unsafe") {
            no(vec![with_goal(problem("`raw` has goals", "src/file.rs", 2, 4), "x-requires", 2, "p")])
        } else {
            yes()
        }
    };
    let marked = |text: &str| {
        *seen.lock().unwrap() = text.to_string();
        yes()
    };
    let report = report("fn odd() -> u8 { strange!() }\nfn raw() -> u8 { unsafe { x } }\nfn fine() {}\n", false, plain, marked);
    assert_eq!((safe(&report), panics(&report)), (vec!["unknown", "no", "yes, if"], vec!["unknown", "unknown", "never"]));
    assert_eq!(report.aside.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["odd", "raw"]);
    let [.., assumes, limit] = &report.notes[..] else { panic!("{:?}", report.notes) };
    assert!(assumes.contains("assumes that `odd` and `raw` are safe"));
    assert!(limit.starts_with("There is unsafe code in this crate.") && limit.contains("`panic = \"abort\"`"), "{limit}");
    let seen = seen.into_inner().unwrap();
    let lines: Vec<&str> = seen.split('\n').collect();
    assert_eq!(lines[2], "#[never_panics] fn fine() {}");
    assert!(!lines[..2].concat().contains("never_panics"));
}

#[test]
fn a_problem_outside_every_body_stops_the_check() {
    let macros = "macro_rules! make { () => { fn odd(x: Odd) {} } }\nmake!();\nfn fine() {}\n";
    for (code, line, column) in [("fn odd() -> u8 { strange!() }\nfn fine() {}\n", 1, 13), (macros, 2, 1)] {
        let report = report(code, false, |_| no(vec![problem("no such type", "src/file.rs", line, column)]), |_| yes());
        assert!(safe(&report).iter().all(|s| *s == "unknown"));
        assert_eq!(report.refused.iter().map(|p| p.message.as_str()).collect::<Vec<_>>(), ["no such type"]);
    }
}

#[test]
fn a_function_that_a_macro_writes() {
    let code = "macro_rules! make { ($t:ty) => { impl T for $t { fn raw(self) -> u8 { unsafe { x } } fn ok() {} } }; }\nmake!(u8);\nfn fine() {}\n";
    let goal = with_goal(problem("`impl-T-for-u8-raw` has goals that its tactic doesn't prove", "src/file.rs", 2, 1), "x-requires", 2, "p");
    let plain = |text: &str| {
        if text.contains("unsafe") {
            return no(vec![goal.clone()]);
        }
        assert!(text.contains("fn ok() {}") && text.contains("loop {}"));
        yes()
    };
    let report = report(code, false, plain, |_| yes());
    assert_eq!(report.functions.iter().map(|v| (v.id.as_str(), v.safe)).collect::<Vec<_>>(), [("fine", "yes, if"), ("make!::raw", "no")]);
    assert_eq!(report.aside.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["make!::raw"]);
}

/// Rattle gives the place of the whole call, and names the function that it is about.
#[test]
fn a_problem_in_one_function_of_a_call() {
    let code = "macro_rules! f { ($(fn $n:ident() $b:block)+) => { $(#[inline] fn $n() $b)+ } }\nf! { fn raw() { one() } fn a_raw() { two() } fn fine() {} }\n";
    let of = |name: &'static str| {
        move |text: &str| {
            let goal = with_goal(problem(&format!("`{name}` has goals that proofs/ doesn't answer"), "src/file.rs", 2, 1), "x-requires", 2, "p");
            if text.contains("one()") { no(vec![goal]) } else { yes() }
        }
    };
    let found = report(code, false, of("raw"), |_| yes());
    assert_eq!(safe(&found), ["no", "yes, if", "yes, if"]);
    // The name is matched as a whole, with or without its module.
    assert_eq!(safe(&report(code, false, of("low-raw"), |_| yes())), ["no", "yes, if", "yes, if"]);
    // A name that no function there has says nothing, so the call goes.
    let other = report(code, false, of("other"), |_| yes());
    assert!(!safe(&other).contains(&"yes, if") && !safe(&other).contains(&"yes"), "{:?}", safe(&other));
}

#[test]
fn an_impl_of_sync() {
    let plain = |text: &str| if text.contains("Sync") { no(vec![problem("this impl would let another thread", "src/file.rs", 2, 1)]) } else { yes() };
    let report = report("struct S<T>(T);\nunsafe impl<T> Sync for S<T> where T: Sync {}\nfn fine() {}\n", false, plain, |_| yes());
    assert_eq!(safe(&report), ["yes, if"]);
    assert_eq!(serde_json::to_string(&report.aside).unwrap(), r#"[{"file":"file.rs","id":"unsafe impl Sync for S","line":2}]"#);
}

#[test]
fn checks_that_share_a_build_keep_their_own_answers() {
    let sizes = Mutex::new(vec![]);
    let build = |crates: &Crates| {
        sizes.lock().unwrap().push(crates.len());
        Ok(crates.iter().map(|(name, c)| (name.clone(), c.files.get("lib.rt").map_or(yes(), |text| stand_in(text)))).collect())
    };
    let texts = [FILE.to_string(), "\n\nfn fine() {}\n".to_string(), FILE.replace("fine", "good")];
    let crates = || texts.iter().enumerate().map(|(i, text)| Arc::new(one_file(&format!("/{i}"), text)));
    let reports = rounds::run(crates().map(|c| move |ask: &rox::rattle::Build| check(c, ask, false, false)).collect(), &build);
    let found: Vec<Vec<&str>> = reports.iter().map(|r| panics(r.as_ref().unwrap())).collect();
    assert_eq!(found, [vec!["may", "may", "never"], vec!["never"], vec!["may", "may", "never"]]);
    assert_eq!(sizes.into_inner().unwrap(), [6, 2, 2]);

    let failing = |_: &Crates| Err(Unavailable("no".to_string()));
    let reports = rounds::run(crates().map(|c| move |ask: &rox::rattle::Build| check(c, ask, false, false)).collect(), &failing);
    assert!(reports.iter().all(|r| *r == Err(Unavailable("no".to_string()))), "a build that fails stops them all");
}

#[test]
fn two_checks_that_use_one_name_get_their_own_answers() {
    let sizes = Mutex::new(vec![]);
    let build = |crates: &Crates| {
        sizes.lock().unwrap().push(crates.len());
        Ok(crates.iter().map(|(name, c)| (name.clone(), no(vec![problem(&c.root, "", 0, 0)]))).collect())
    };
    let job = |root: &'static str| {
        move |ask: &rox::rattle::Build| {
            let package = Arc::new(Package { root: root.to_string(), ..Package::default() });
            ask(&Crates::from([("same".to_string(), package)])).unwrap()["same"].problems[0].message.clone()
        }
    };
    assert_eq!(rounds::run(["a", "b", "a"].map(job).into(), &build), ["a", "b", "a"]);
    assert_eq!(sizes.into_inner().unwrap(), [2], "the same crate is built once");
}

/// Rox says that it left something out only if it did.
#[test]
fn a_refusal_that_nothing_gets_past() {
    let refuse = |_: &str| no(vec![problem("nothing named `other` is in scope", "src/file.rs", 1, 5)]);
    let report = report("use other::Thing;\nfn f() {}\n", false, refuse, |_| yes());
    assert_eq!((report.builds, report.refused.len(), safe(&report)), (1, 1, vec!["unknown"]));
    assert!(!report.notes.iter().any(|note| note.contains("left that out")), "{:?}", report.notes);
}

/// Two derives of one type can fail in the same build, and exempting the type settles both.
#[test]
fn two_derives_of_one_type() {
    let answer = |text: &str| {
        if text.contains("#[partial] struct T") {
            return yes();
        }
        let goal = |name: &str| with_goal(problem(&format!("`T-impl-{name}` has goals"), "src/lib.rt", 2, 1), "clone-allowed", 2, "p");
        no(vec![goal("Drop-drop"), goal("Clone-clone")])
    };
    let one = report("\n#[derive(Clone)] struct T(u8);\nfn f() {}\n", false, |_| yes(), answer);
    assert_eq!((panics(&one), one.builds), (vec!["never"], 2));
    // If that doesn't settle it, Rox stops instead of asking the same again.
    let goal = with_goal(problem("`T-impl-Clone-clone` has goals", "src/lib.rt", 2, 1), "clone-allowed", 2, "p");
    let never = report("\n#[derive(Clone)] struct T(u8);\nfn f() {}\n", false, |_| yes(), |_| no(vec![goal.clone(), goal.clone()]));
    assert_eq!((panics(&never), never.builds), (vec!["unknown"], 3));
}

/// Rattle can fail on one crate without saying where. That costs the others in the same build nothing.
#[test]
fn a_crate_that_fails_alone() {
    let build = |crates: &Crates| {
        let answer = |odd: bool| Verdict { failed: odd.then(|| "it can't read x.rt".to_string()), proved: !odd, ..Verdict::default() };
        Ok(crates.iter().map(|(name, each)| (name.clone(), answer(format!("{each:?}").contains("odd")))).collect())
    };
    let job = |code: &'static str| move |ask: &rox::rattle::Build| check(Arc::new(one_file(&format!("/{code}"), code)), ask, false, false);
    let found = rounds::run(vec![job("fn odd() {}"), job("fn fine() {}")], &build);
    assert_eq!(found[0].as_ref().unwrap_err().0, "it can't read x.rt");
    assert_eq!(panics(found[1].as_ref().unwrap()), ["never"]);
}

#[test]
fn a_module_named_by_a_keyword() {
    let folder = crate::Folder::default();
    folder.write("impl.rs", "pub fn inside() {}");
    let root = folder.write("lib.rs", "mod r#impl;");
    let found = rox::krate::find(&root, &Default::default()).unwrap();
    assert_eq!(found.files.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["lib.rs", "impl.rs"]);
}

/// Rattle numbers the goals of one function that would have the same name.
#[test]
fn a_goal_with_a_number() {
    let answer = |text: &str| {
        let goal = with_goal(problem("goals", "src/lib.rt", 1, 17), "drop-a-allowed-2", 1, "p");
        if text.contains("#[never_panics] fn f") { no(vec![goal]) } else { yes() }
    };
    let found = report("fn f() {}\nfn g() {}\n", false, |_| yes(), answer);
    assert_eq!(panics(&found), ["may", "never"]);
    assert!(!found.functions[0].reasons[0].message.contains("allowed"));
}

/// A type with no derive can't be exempted, so Rox marks the others one by one.
#[test]
fn a_field_whose_drop_may_panic() {
    let goal = with_goal(problem("`T-impl-Drop-drop` has goals", "src/lib.rt", 2, 1), "drop-value-a-allowed", 2, "p");
    let answer = |text: &str| if text.contains("#![total(derives)]") { no(vec![goal.clone()]) } else { yes() };
    let found = report("\nstruct T { a: A }\nfn f() {}\n", false, |_| yes(), answer);
    assert_eq!((panics(&found), found.builds), (vec!["never"], 2));
    let never = report("\nstruct T { a: A }\nfn f() {}\n", false, |_| yes(), |_| no(vec![goal.clone()]));
    assert_eq!((panics(&never), never.builds), (vec!["unknown"], 2));
}

/// Rattle names the place in the macro, and only its callers need it.
#[test]
fn a_problem_inside_a_macro_that_functions_call() {
    let code = "macro_rules! low { () => { 1u8 as odd } }\nmacro_rules! high { () => { low!() } }\nfn a() { low!(); }\nfn b() { high!(); }\nfn c() {}\n";
    let answer = |text: &str| if text.contains("{ low!(); }") { no(vec![problem("nothing named `odd` is in scope", "src/file.rs", 1, 35)]) } else { yes() };
    let one = report(code, false, answer, |_| yes());
    assert_eq!((panics(&one), one.builds, one.refused.len()), (vec!["unknown", "unknown", "never"], 2, 0));
    assert!(one.functions[1].reasons[0].message.contains("in `low!`"), "{:?}", one.functions[1]);
    // A call in place of an item could write anything.
    let refuse = |_: &str| no(vec![problem("nothing named `odd` is in scope", "src/file.rs", 1, 35)]);
    assert_eq!(report(&format!("{code}low!();\n"), false, refuse, |_| yes()).refused.len(), 1);
}

/// Rattle reads what a `cfg` turns off, and can stop there. Nothing of it is built, so Rox leaves it out and goes on.
#[test]
fn what_is_off_and_refused() {
    let code = "#[cfg(windows)]\nunion U { a: u8 }\nfn f() {}\n";
    let answer = |text: &str| if text.contains("union") { no(vec![problem("unions aren't supported yet", "src/file.rs", 2, 1)]) } else { yes() };
    let one = report(code, false, answer, |_| yes());
    assert_eq!((panics(&one), one.builds, one.refused.len()), (vec!["never"], 2, 0));
    assert!(one.notes.iter().any(|note| note.contains("turns off file.rs line 2")), "{:?}", one.notes);
    // What is on goes only as an item that Rattle can't read, and Rox says that.
    let on = report(&code.replace("windows", "unix"), false, answer, |_| yes());
    assert!(on.notes.iter().any(|note| note.contains("left that out")) && !on.notes.iter().any(|note| note.contains("turns off")), "{:?}", on.notes);
}

const ASKS: &str = "//@ requires i > 0\nunsafe fn raw(i: u8) {}\nfn keeps() { raw(1) }\nfn breaks() { raw(0) }\n";

/// Rattle first sees the code without rules. It proves nothing there about `raw`, so Rox asks again with them.
#[test]
fn what_an_unsafe_function_requires() {
    let answer = |text: &str| {
        let goal = |line: usize, name: &str| {
            let file = if text.contains("requires {") { "src/lib.rt" } else { "src/file.rs" };
            no(vec![with_goal(problem("goals", file, line, text.lines().nth(line - 1).unwrap().find("fn ").unwrap() + 1), name, line, "p")])
        };
        match text {
            _ if !text.contains("requires { (0 < i) }") => goal(2, "get_unchecked-requires"),
            _ if text.contains("raw(0)") => goal(4, "raw-requires"),
            _ => yes(),
        }
    };
    let found = report(ASKS, false, answer, |_| yes());
    assert_eq!(safe(&found), ["yes, if", "yes, if", "no"]);
    assert_eq!(found.functions[0].rules[0].proved, "callers");
    assert_eq!(found.functions[2].reasons[0].message, "calls `raw`, which requires i > 0, and that isn't proved here");
    assert_eq!(found.builds, 3);
}

/// Without a problem Rox would never ask again, and nobody would have checked the callers.
#[test]
fn callers_are_checked_even_if_nothing_else_needs_it() {
    let seen = Mutex::new(vec![]);
    let answer = |text: &str| {
        seen.lock().unwrap().push(text.contains("requires {"));
        yes()
    };
    let found = report(ASKS, false, answer, |_| yes());
    assert_eq!((safe(&found), seen.into_inner().unwrap()), (vec!["yes"; 3], vec![false, true]));
}

/// The file goes back to having no rules, and then nothing excuses `raw`.
#[test]
fn a_file_that_rattle_takes_only_without_rules() {
    let answer = |text: &str| {
        if text.contains("requires {") {
            return no(vec![problem("a `cfg` needs an .rs file", "src/lib.rt", 3, 1)]);
        }
        if text.contains("raw(i: u8) {}") { no(vec![with_goal(problem("goals", "src/file.rs", 2, 10), "get_unchecked-requires", 2, "p")]) } else { yes() }
    };
    let found = report(ASKS, false, answer, |_| yes());
    assert_eq!((safe(&found), found.functions[0].rules[0].proved), (vec!["no", "yes, if", "yes, if"], "unknown"));
}

/// What isn't proved can't make anything else safe.
#[test]
fn a_rule_that_fails_where_safety_needs_it() {
    let code = "//@ ensures result > 0\nfn gives() -> u8 { 0 }\nfn takes() { raw(gives()) }\n";
    let answer = |text: &str| match text.contains("ensures {") {
        true => no(vec![with_goal(problem("goals", "src/lib.rt", 2, 4), "returns", 2, "p")]),
        false if text.contains("raw(gives())") => no(vec![with_goal(problem("goals", "src/file.rs", 3, 4), "raw-requires", 3, "p")]),
        false => yes(),
    };
    let found = report(code, false, answer, |_| yes());
    assert_eq!((safe(&found), found.functions[0].rules[0].proved), (vec!["yes, if", "no"], "no"));
}

/// Rattle's name for a callee has its type. One of ours with the same last word isn't it.
#[test]
fn a_callee_is_named_only_if_its_type_fits() {
    let code = "struct Ours; impl Drop for Ours { fn drop(&mut self) {} }\nfn read() {}\nfn f() {}\n";
    for (callee, expected) in [
        ("bytes-impl-Drop-for-Bytes-drop", "calls `Bytes::drop`, which may panic"),
        ("impl-Drop-for-Ours-drop", "calls `Ours::drop`, which may panic"),
        ("io-impl-Read-for-File-read", "`step` may panic, as far as Rox can tell"),
        ("read", "calls `read`, which may panic"),
    ] {
        let answer = |text: &str| match text.contains("#[never_panics] fn f") {
            true => no(vec![with_goal(problem("goals", "src/lib.rt", 3, 17), "step-allowed", 3, &format!("({callee}-panics_only_if this-call args.a) → (p)"))]),
            false => yes(),
        };
        let found = report(code, false, |_| yes(), answer);
        assert_eq!(found.functions.last().unwrap().reasons[0].message, expected, "{callee}");
    }
}

/// Rattle puts what a body borrows for too short a time at the type that the function returns.
#[test]
fn a_borrow_that_a_header_is_blamed_for() {
    let code = "fn a(x: &u8) -> &u8 { b(x) }\nfn c() {}\n";
    let short = |text: &str| if text.contains("b(x)") { no(vec![problem("a borrowed value doesn't live long enough", "src/file.rs", 1, 17)]) } else { yes() };
    let found = report(code, false, short, |_| yes());
    assert_eq!((found.functions.len(), found.refused.len(), found.aside.len()), (2, 0, 1));
    // Without its body, it can only be the header, and then the function goes.
    let always = |text: &str| if text.contains("fn a") { no(vec![problem("a borrowed value doesn't live long enough", "src/file.rs", 1, 17)]) } else { yes() };
    assert_eq!(safe(&report(code, false, always, |_| yes())), ["unknown", "yes, if"]);
}

/// A name that Rattle keeps for itself costs its own file the marks, and no type its derives.
#[test]
fn a_name_that_rattle_keeps_for_itself() {
    let answer = |text: &str| {
        let is_marked = text.contains("#![total(derives)]") || text.contains("#[never_panics]");
        if is_marked { no(vec![problem("`ensures` is a keyword in a `.rt` file, so it can't be a name", "src/lib.rt", 2, 4)]) } else { yes() }
    };
    let found = report("#[derive(Clone)] struct T;\ntrait R { fn ensures(); }\nfn f() {}\n", false, |_| yes(), answer);
    assert_eq!((safe(&found), found.builds), (vec!["yes"], 2));
    assert!(found.notes.iter().any(|note| note.contains("`ensures` is a keyword")), "{:?}", found.notes);
}
