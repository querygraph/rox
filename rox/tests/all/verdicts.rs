//! What Rox gives other programs as `verdicts-1`, and that the editor says the same of each function.

use crate::{Folder, yes};
use rox::check::{check, unanswered};
use rox::examples::{Example, Tested};
use rox::krate::{Crate, find};
use rox::rattle::{Crates, late};
use rox::report::{Place, Reason, Report, RuleVerdict, Verdict};
use rox::rules::sha256;
use rox::verdicts::{listed, sentence, verdict};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

const FIVE: [&str; 5] = ["proved", "partial", "refuted", "open", "unknown"];
/// What the editor's tests read too: a report, and what Rox makes of it.
const KEPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/verdicts.json");
const FILES: [(&str, &str); 2] = [("a.rs", "fn f() {}"), ("b.rs", "fn g() {}")];

fn list(of: &Value) -> Vec<Value> {
    of.as_array().cloned().unwrap_or_default()
}

fn portable(file: &str) -> bool {
    let drive = file.as_bytes().first().is_some_and(u8::is_ascii_alphabetic) && file.as_bytes().get(1) == Some(&b':');
    !(file.starts_with(['/', '\\']) || drive || file.contains('\\') || file.split('/').any(|part| part == ".."))
}

/// Reads a report as `editors/core/test/verdicts-1.ts` does, and refuses what that refuses.
fn read(report: &Value) -> Result<Vec<Value>, String> {
    let named = |name: &Value| name.as_str().is_some_and(|name| !name.is_empty());
    let is_one = report["format"] == "verdicts-1" && named(&report["tool"]) && report.get("unit").is_none_or(named);
    let functions = report["functions"].as_array().filter(|_| is_one).ok_or("This is something else.")?;
    let mut seen = BTreeSet::new();
    for each in functions {
        let wrong = |what: &str| format!("{} {}: {what}.", each["file"], each["function"]);
        let (given, asked, why) = (list(&each["given"]), list(&each["asked"]), list(&each["why"]));
        let is_place = |at: &Value| at["file"].as_str().is_some_and(portable) && at["line"].as_u64().is_some_and(|line| line > 0);
        if !(is_place(each) && why.iter().all(is_place)) {
            return Err(wrong("a place that means nothing elsewhere"));
        }
        if !std::iter::once(&each["verdict"]).chain(asked.iter().map(|rule| &rule["verdict"])).all(|v| v.as_str().is_some_and(|v| FIVE.contains(&v))) {
            return Err(wrong("an unknown verdict"));
        }
        let texts = given.iter().chain(asked.iter().map(|rule| &rule["text"])).chain(why.iter().flat_map(|each| [&each["cause"], &each["message"]]));
        if !texts.chain(why.iter().filter_map(|each| each.get("waitsFor"))).all(named) {
            return Err(wrong("an empty text"));
        }
        let proved = each["verdict"] == "proved";
        if proved && (!why.is_empty() || asked.iter().any(|rule| rule["verdict"] != "proved")) {
            return Err(wrong("proved, and also not"));
        }
        if !proved && why.is_empty() {
            return Err(wrong("no reason"));
        }
        if !seen.insert((each["file"].to_string(), each["function"].to_string())) {
            return Err(wrong("two verdicts"));
        }
    }
    Ok(functions.clone())
}

/// The functions without a verdict, by cause or by what they wait for: the most first, and then by the text.
fn waits(functions: &[Value], by: &str) -> Vec<(String, usize)> {
    let mut counts = BTreeMap::<String, usize>::new();
    for each in functions.iter().filter(|each| each["verdict"] == "unknown") {
        let whats: BTreeSet<String> = list(&each["why"]).iter().filter_map(|why| why[by].as_str().map(str::to_string)).collect();
        whats.into_iter().for_each(|what| *counts.entry(what).or_default() += 1);
    }
    let mut all: Vec<_> = counts.into_iter().collect();
    all.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    all
}

#[test]
fn this_reader_reads_the_shared_cases_as_they_say() {
    let all: Value = serde_json::from_str(include_str!("../../../editors/core/test/cases/verdicts-1.json")).unwrap();
    let cases = all["cases"].as_array().unwrap();
    assert!(cases.len() > 10);
    for case in cases {
        let mut report = json!({"format": case.get("format").unwrap_or(&json!("verdicts-1")), "tool": "t", "functions": case["functions"]});
        if let Some(unit) = case.get("unit") {
            report["unit"] = unit.clone();
        }
        let why = &case["why"];
        if case["refused"] == true {
            assert!(read(&report).is_err(), "{why}");
            continue;
        }
        let functions = read(&report).unwrap_or_else(|wrong| panic!("{why}: {wrong}"));
        let counted = |by: &str| json!(waits(&functions, by));
        assert_eq!(counted("cause"), case["waits"], "{why}");
        assert_eq!(counted("waitsFor"), *case.get("waitsFor").unwrap_or(&json!([])), "{why}");
    }
}

fn function(id: &str, line: usize) -> Verdict {
    Verdict {
        file: "a.rs".to_string(),
        name: id.to_string(),
        id: id.to_string(),
        line,
        end_line: line,
        safe: "yes",
        panics: "never",
        reasons: vec![],
        rules: vec![],
        ends: "not asked",
        example: None,
        promise: None,
        assumes_type_parameters: false,
    }
}

fn rule(text: &str, proved: &'static str) -> RuleVerdict {
    RuleVerdict { line: 1, text: text.to_string(), proved, tested: None }
}

/// One function for each answer that Rox gives, with the verdict that it has.
fn answers() -> Vec<(Verdict, &'static str)> {
    let mut all: Vec<(Verdict, &'static str)> = vec![];
    let mut add = |id: &str, verdict: &'static str, change: &dyn Fn(&mut Verdict)| {
        let mut one = function(id, all.len() + 1);
        change(&mut one);
        all.push((one, verdict));
    };
    let broken = |call: &str| RuleVerdict { tested: Some(Tested { held: None, broken: Some(call.to_string()) }), ..rule("ensures result > a", "no") };
    add("plain", "proved", &|_| {});
    add("ruled", "proved", &|f| (f.panics, f.rules) = ("only when its rule says", vec![rule("panics only when a == 0", "yes")]));
    add("asks", "proved", &|f| f.rules = vec![rule("requires a > 0", "callers"), rule("ensures result > 0", "yes")]);
    add("measured", "proved", &|f| f.rules = vec![rule("decreases n", "not asked")]);
    add("generic", "proved", &|f| f.assumes_type_parameters = true);
    add("ending", "proved", &|f| f.ends = "yes");
    add("ruled_ending", "proved", &|f| (f.panics, f.ends, f.rules) = ("only when its rule says", "yes", vec![rule("panics only when a == 0", "yes")]));
    add("looping", "partial", &|f| (f.ends, f.reasons) = ("no", vec![Reason::new(8, "may not end: calls `slow`, which may not end")]));
    add("ruled_looping", "partial", &|f| (f.panics, f.ends, f.rules) = ("only when its rule says", "no", vec![rule("panics only when a == 0", "yes")]));
    add("unsure_end", "partial", &|f| f.ends = "unknown");
    add("divides", "partial", &|f| (f.panics, f.reasons) = ("may", vec![Reason::new(11, "may divide by zero")]));
    add("shown", "partial", &|f| {
        (f.panics, f.reasons) = ("may", vec![Reason::new(12, "may divide by zero")]);
        f.example = Some(Example { call: "shown(0)".to_string(), file: "a.rs".to_string(), line: 40, message: "attempt to divide by zero".to_string() });
    });
    add("aside", "partial", &|f| f.safe = "yes, if");
    add("aside_asks", "partial", &|f| (f.safe, f.rules) = ("yes, if", vec![rule("requires a > 0", "callers")]));
    add("aside_open", "open", &|f| (f.safe, f.rules) = ("yes, if", vec![rule("ensures result > a", "no")]));
    add("open_rule", "open", &|f| (f.rules, f.reasons) = (vec![rule("ensures result > a", "no")], vec![Reason::new(16, "this needs a proof of `result > a`")]));
    add("tested", "open", &|f| f.rules = vec![RuleVerdict { tested: Some(Tested { held: Some(100), broken: None }), ..rule("ensures result > a", "no") }]);
    add("broken", "refuted", &|f| f.rules = vec![broken("broken(3)")]);
    add("aside_broken", "refuted", &|f| (f.safe, f.rules) = ("yes, if", vec![broken("aside_broken(3)")]));
    add("raw", "open", &|f| (f.safe, f.panics, f.reasons) = ("no", "unknown", vec![Reason::new(20, "this reads through a pointer that may be null")]));
    add("raw_asks", "open", &|f| (f.safe, f.panics, f.rules) = ("no", "unknown", vec![rule("requires a > 0", "callers")]));
    add("unsure_rule", "unknown", &|f| f.rules = vec![rule("ensures result > a", "unknown")]);
    add("silent", "unknown", &|f| f.panics = "unknown");
    add("left", "unknown", &|f| (f.safe, f.panics, f.reasons) = ("unknown", "unknown", vec![Reason::new(24, "this needs `Thing`, which Rox left out")]));
    add("stuck", "unknown", &|f| (f.safe, f.panics) = ("unknown", "unknown"));
    // Nothing is proved about a function that isn't known to be safe, whatever else the report says.
    add("stuck_too", "unknown", &|f| f.safe = "unknown");
    // With `--ends`, Rox asks whether a function ends only if it never panics. Of the others it knows nothing, and says so.
    add("ruled_unsure", "partial", &|f| (f.panics, f.ends, f.rules) = ("only when its rule says", "unknown", vec![rule("panics only when a == 0", "yes")]));
    add("divides_unsure", "partial", &|f| (f.panics, f.ends, f.reasons) = ("may", "unknown", vec![Reason::new(28, "may divide by zero")]));
    all
}

fn report() -> Report {
    let sources: Map<String, Value> = FILES.iter().map(|(name, text)| (name.to_string(), json!(sha256(text.as_bytes())))).collect();
    let mut report = Report::new(String::new(), &[], sources);
    report.functions = answers().into_iter().map(|(function, _)| function).collect();
    let message = "this needs `large 2.1` and `other 0.3.0`, and Rox can't leave it out: a type of it is in a signature".to_string();
    report.refused = vec![Place { file: "b.rs".to_string(), line: 4, message }];
    report
}

/// A file from the folder of the package, where the crate's own folder is `src`.
fn named(file: &str) -> String {
    format!("src/{file}")
}

#[test]
fn each_answer_has_its_verdict() {
    for (function, expected) in answers() {
        assert_eq!(verdict(&function), expected, "{}", function.id);
    }
}

#[test]
fn what_rox_writes_is_read() {
    let report = report();
    let shown: Vec<&Verdict> = report.functions.iter().collect();
    let said = listed("small 1.0", &named, &shown, &report).unwrap();
    let functions = read(&said).unwrap();
    assert_eq!((said["tool"].as_str(), said["unit"].as_str(), functions.len()), (Some("rox"), Some("small 1.0"), shown.len()));
    assert!(listed("", &named, &shown, &report).unwrap().get("unit").is_none());
    let of = |id: &str| functions.iter().find(|each| each["function"] == id).unwrap().clone();
    // A file has the name that other programs know it by, and a function the one that the function list has.
    assert_eq!((&of("plain")["file"], &of("plain")["line"], &of("asks")["line"]), (&json!("src/a.rs"), &json!(1), &json!(3)));
    // What Rox asks by itself comes first, in words that never change, and a rule for the callers is given and not asked.
    assert_eq!(of("asks")["given"], json!(["requires a > 0"]));
    assert_eq!(
        of("asks")["asked"],
        json!([{"text": "safe", "verdict": "proved"}, {"text": "never panics", "verdict": "proved"}, {"text": "ensures result > 0", "verdict": "proved"}])
    );
    assert_eq!(of("ruled")["asked"], json!([{"text": "safe", "verdict": "proved"}, {"text": "panics only when a == 0", "verdict": "proved"}]));
    assert_eq!(of("measured")["asked"], of("plain")["asked"]);
    assert_eq!(of("ending")["asked"][2], json!({"text": "ends", "verdict": "proved"}));
    assert_eq!(of("generic")["given"], json!(["never panics if its type parameters' methods don't"]));
    assert_eq!((&of("aside")["given"], &of("aside")["asked"][0]), (&json!(["safe if those set aside are"]), &json!({"text": "safe", "verdict": "proved"})));
    assert_eq!(of("aside_asks")["given"], json!(["requires a > 0", "safe if those set aside are"]));
    // A call that breaks a rule is an input that anybody can try, so the rule is refuted, and the function with it.
    assert_eq!(of("broken")["asked"][2], json!({"text": "ensures result > a", "verdict": "refuted"}));
    assert_eq!(
        of("broken")["why"],
        json!([{"cause": "a call breaks a rule", "message": "wrong after `broken(3)`: ensures result > a", "file": "src/a.rs", "line": 1}])
    );
    assert_eq!(of("tested")["asked"][2]["verdict"], "open");
    assert_eq!(
        of("shown")["why"][1],
        json!({"cause": "a call panics", "message": "`shown(0)` panics: attempt to divide by zero", "file": "src/a.rs", "line": 40})
    );
    // A cause has no name of this code in it, and the message keeps them.
    assert_eq!(
        of("left")["why"],
        json!([{"cause": "this needs `..`, which Rox left out", "message": "this needs `Thing`, which Rox left out", "file": "src/a.rs", "line": 24}])
    );
    // A function with nothing of its own to say waits where the crate stopped, once for each crate that the place names.
    let cause = "something here needs a crate without a verdict, and a type of it is in a signature";
    let waiting: Vec<Value> = ["large 2.1", "other 0.3.0"]
        .iter()
        .map(|other| json!({"cause": cause, "message": report.refused[0].message, "file": "src/b.rs", "line": 4, "waitsFor": other}))
        .collect();
    assert_eq!(of("stuck")["why"], json!(waiting));
    // So do the others without a verdict that have no reason of their own.
    assert_eq!(waits(&functions, "waitsFor"), [("large 2.1".to_string(), 4), ("other 0.3.0".to_string(), 4)]);
    assert_eq!(waits(&functions, "cause")[0], (cause.to_string(), 4));
    assert_eq!(
        of("unsure_end")["why"],
        json!([{"cause": "ends isn't confirmed", "message": "Rox couldn't find out whether it ends", "file": "src/a.rs", "line": 10}])
    );
    let unasked = json!({"cause": "ends is asked only of a function that never panics", "message": "Rox asks whether a function ends only if it never panics", "file": "src/a.rs", "line": 27});
    assert_eq!((&of("ruled_unsure")["asked"][1], &of("ruled_unsure")["why"]), (&json!({"text": "ends", "verdict": "unknown"}), &json!([unasked])));
    assert_eq!((of("divides_unsure")["why"][0]["cause"].as_str(), of("divides_unsure")["why"][1]["line"].as_u64()), (Some("may divide by zero"), Some(28)));
    assert_eq!(of("aside")["why"], json!([{"cause": "functions set aside", "message": "safe if those set aside are", "file": "src/a.rs", "line": 13}]));
}

#[test]
fn a_function_that_is_not_proved_always_has_a_reason() {
    // Also when Rox stopped nowhere and Rattle gave none.
    let mut report = report();
    report.refused = vec![];
    let shown: Vec<&Verdict> = report.functions.iter().collect();
    let functions = read(&listed("", &named, &shown, &report).unwrap()).unwrap();
    let of = |id: &str| functions.iter().find(|each| each["function"] == id).unwrap().clone();
    assert_eq!(
        of("silent")["why"],
        json!([{"cause": "panics aren't confirmed", "message": "whether it panics isn't confirmed", "file": "src/a.rs", "line": 23}])
    );
    assert_eq!(
        of("unsure_rule")["why"],
        json!([{"cause": "a rule isn't confirmed", "message": "`ensures result > a` isn't confirmed", "file": "src/a.rs", "line": 1}])
    );
    assert_eq!(
        of("aside_open")["why"],
        json!([{"cause": "a rule isn't proved", "message": "`ensures result > a` isn't proved", "file": "src/a.rs", "line": 1}])
    );
    assert_eq!(of("raw_asks")["why"][0]["cause"], "not proved safe");
    assert_eq!(of("stuck")["why"][0]["cause"], "safe isn't confirmed");
    for each in &functions {
        assert_eq!(each["verdict"] == "proved", list(&each["why"]).is_empty(), "{}", each["function"]);
    }
}

#[test]
fn a_place_means_the_same_elsewhere() {
    let mut report = report();
    // Rattle can stop in a file that isn't the crate's, and a line can be missing. Then the reason is at the function.
    report.refused = vec![Place { file: "/rattle/core/num.rs".to_string(), line: 7, message: "Rattle can't read this".to_string() }];
    report.functions[11].example.as_mut().unwrap().line = 0;
    let shown: Vec<&Verdict> = report.functions.iter().collect();
    let functions = read(&listed("", &named, &shown, &report).unwrap()).unwrap();
    let of = |id: &str| functions.iter().find(|each| each["function"] == id).unwrap().clone();
    assert_eq!(of("stuck")["why"], json!([{"cause": "Rattle can't read this", "message": "Rattle can't read this", "file": "src/a.rs", "line": 25}]));
    assert_eq!((&of("shown")["why"][1]["file"], &of("shown")["why"][1]["line"]), (&json!("src/a.rs"), &json!(12)));
    // A file above the crate's own folder has a name too, if it is in the package.
    let of = Crate { folder: "/work/small/src".into(), home: "/work/small".into(), ..Crate::default() };
    assert_eq!([of.from_home("lib.rs"), of.from_home("a/b.rs"), of.from_home("../build/made.rs")], ["src/lib.rs", "src/a/b.rs", "build/made.rs"]);
    assert_eq!(Crate::default().from_home("lib.rs"), "lib.rs");
    // One outside has none, and a list without its functions would say less than it seems to.
    let outside = Crate { folder: "/work/small".into(), home: "/work/small".into(), ..Crate::default() };
    report.functions[0].file = "../other.rs".to_string();
    let shown: Vec<&Verdict> = report.functions.iter().collect();
    let refusal = listed("", &|file| outside.from_home(file), &shown, &report).unwrap_err();
    assert!(refusal.starts_with("../other.rs lies outside the folder of its package"), "{refusal}");
}

/// A crate on disk, read as `rox verdicts` reads it, and proved by a stand-in.
#[test]
fn a_crate_has_its_name_and_its_files_from_its_package() {
    let folder = Folder::default();
    folder.write("Cargo.toml", "[package]\nname = \"small\"\nversion = \"1.2.0\"\nedition = \"2024\"\n");
    folder.write("src/lib.rs", "mod level;\n#[path = \"../extra.rs\"]\nmod extra;\npub fn a() {}\n");
    folder.write("src/level.rs", "pub fn b() {}\n");
    folder.write("extra.rs", "pub fn c() {}\n");
    let of = Arc::new(find(&folder.0, &Default::default()).unwrap());
    let build = |crates: &Crates| Ok(crates.keys().map(|name| (name.clone(), yes())).collect());
    let named = |file: &str| of.from_home(file);
    let places = |report: &rox::report::Report| {
        let said = listed(&of.unit, &named, &report.functions.iter().collect::<Vec<_>>(), report).unwrap();
        let functions = read(&said).unwrap();
        let each = |f: &Value| format!("{} {} {}", f["file"].as_str().unwrap(), f["function"].as_str().unwrap(), f["verdict"].as_str().unwrap());
        (said["unit"].clone(), functions.iter().map(each).collect::<Vec<_>>(), functions)
    };
    let (unit, mut found, _) = places(&check(of.clone(), &build, false, false).unwrap());
    found.sort();
    assert_eq!(
        (unit, found),
        (json!("small 1.2.0"), vec!["extra.rs c proved".to_string(), "src/level.rs b proved".to_string(), "src/lib.rs a proved".to_string()])
    );
    // If Rattle takes too long for it, each function is still listed, and says so.
    let (_, mut found, functions) = places(&unanswered(of.clone(), &late()));
    found.sort();
    assert_eq!(found, ["extra.rs c unknown", "src/level.rs b unknown", "src/lib.rs a unknown"]);
    let cause = "Rattle needs too long for one step of the crate";
    assert_eq!(functions[0]["why"], json!([{"cause": cause, "message": late(), "file": "src/lib.rs", "line": 1}]));
    assert_eq!(waits(&functions, "cause"), [(cause.to_string(), 3)]);
}

#[test]
fn the_editor_gets_the_same_to_compare() {
    let report = report();
    let shown: Vec<&Verdict> = report.functions.iter().collect();
    let whole = serde_json::to_value(&report).unwrap();
    let kept: Map<String, Value> =
        ["format", "sources", "functions", "refused", "notes", "aside"].iter().map(|key| (key.to_string(), whole[*key].clone())).collect();
    let sentences: Map<String, Value> = shown.iter().map(|each| (each.id.clone(), json!(sentence(each)))).collect();
    let files: Map<String, Value> = FILES.iter().map(|(name, text)| (name.to_string(), json!(text))).collect();
    let about = "A report of `rox check --json` with its files, and what Rox says of it: a line for each function, and `verdicts-1`. \
                 tests/all/verdicts.rs writes this, and editors/vscode/test holds the editor to it.";
    let verdicts = listed("small 1.0", &named, &shown, &report).unwrap();
    let now =
        serde_json::to_string_pretty(&json!({"about": about, "files": files, "report": kept, "sentences": sentences, "verdicts": verdicts})).unwrap() + "\n";
    if std::env::var_os("ROX_KEEP").is_some() {
        std::fs::write(KEPT, &now).unwrap();
    }
    assert!(std::fs::read_to_string(KEPT).is_ok_and(|kept| kept == now), "run this test with ROX_KEEP=1, and then the editor's tests");
}
