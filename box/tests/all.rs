//! Box's answers about packages for which Blood's answers are kept in `tests/samples`.
//!
//! A sample has its source and, under `answers`, what each version of Blood said about it. So these tests need neither Blood
//! nor a network. `report-0.0.24.txt` in a sample is what the registry's own checker made of the same answers: that file is
//! the work of another program, and Box has to give the same bytes.
//! For 0.0.29 the expected reports carry forward the 0.0.28 answers with updated compiler identities. Independent comparison is pending.

mod common;

use blood_box::blood::{Blood, Kept, Said, Silent};
use blood_box::package::Package;
use blood_box::{Stop, check, cli, report, verdicts};
use common::{Short, copy_of, expected, kept, said, samples, versions};
use grotto_verdicts::Verdict::{self, Open, Partial, Proved, Unknown};
use grotto_verdicts::approved;
use serde_json::{Value, json};

const SAMPLES: [&str; 9] = ["broken", "forms", "hidden", "impls", "pages", "pick", "plain", "refused", "wrong"];

/// Opt in with a real compiler. Each run uses copies of our small packages and never edits the sample files.
#[test]
#[ignore = "needs a real Blood 0.0.25, 0.0.26, 0.0.28 or 0.0.29 compiler"]
fn live_blood() {
    for sample in SAMPLES {
        let folder = copy_of(sample, &format!("live-{sample}"));
        let blood = blood_box::blood::Program::at(&folder);
        let version = verdicts::tried(&blood).expect("a supported Blood");
        assert!(verdicts::version(&version).is_some_and(|v| ["0.0.25", "0.0.26", "0.0.28", "0.0.29"].contains(&v)), "{version}");
        let package = Package::read(&folder).expect("a package");
        let actual = said(&blood, &package);
        assert_eq!(actual, right(sample), "{sample} with {version}");
        let checked = check::check(&blood, &folder, None).expect("a live check");
        assert_eq!(checked.status(), actual.1, "{sample}");
        let detailed = checked.site_report();
        for f in detailed["functions"].as_array().unwrap() {
            let sites = &f["compiler_sites"];
            if let Some(rows) = sites["items"].as_array() {
                assert_eq!(sites["status"], "listed", "{f}");
                assert_eq!(f["checks"]["proved"], rows.iter().filter(|row| row["status"] == "proved").count());
                assert_eq!(f["checks"]["remaining"], rows.iter().filter(|row| row["status"] == "retained").count());
            } else {
                assert!(f["checks"].is_null() && sites["reason"]["message"].is_string(), "{f}");
            }
        }
        let expected: Value = serde_json::from_slice(&std::fs::read(samples().join(sample).join("check.json")).unwrap()).unwrap();
        let found = checked.report();
        assert_eq!(expected["sources"], found["sources"], "{sample}");
        for field in ["file", "function", "checks", "promise"] {
            let items = |report: &Value| report["functions"].as_array().unwrap().iter().map(|f| f[field].clone()).collect::<Vec<_>>();
            assert_eq!(items(&found), items(&expected), "{sample} {field}");
        }
        // These packages have the same functions and opposite test outcomes. Verification runs no tests.
        if matches!(sample, "pages" | "wrong") {
            let run = std::process::Command::new(env!("CARGO_BIN_EXE_box")).arg("report").arg(&folder).output().expect("box report");
            let error = String::from_utf8_lossy(&run.stderr);
            if sample == "pages" {
                assert!(run.status.success(), "{error}");
                let report: Value = serde_json::from_slice(&run.stdout).expect("a registry report");
                assert_eq!(report["compiler"], version);
                for engine in ["native", "vm"] {
                    assert_eq!(report["tests"][engine]["passed"], 1, "{engine}");
                    assert_eq!(report["tests"][engine]["failed"], 0, "{engine}");
                }
            } else {
                assert_eq!(run.status.code(), Some(1), "{error}");
                assert!(error.contains("its tests fail") && run.stdout.is_empty(), "{error}");
            }
        }
        eprintln!("{sample} · {} functions · exit {}", actual.0.len(), actual.1);
        std::fs::remove_dir_all(folder).unwrap();
    }
}

/// Kept answers, but for one command, to which this says something else.
struct Changed<'a> {
    kept: Kept,
    command: &'a str,
    instead: Result<Said, Silent>,
}

impl Blood for Changed<'_> {
    fn ask(&self, words: &[&str], limit: u64) -> Result<Said, Silent> {
        if words.first() == Some(&self.command) { self.instead.clone() } else { self.kept.ask(words, limit) }
    }
}

/// The answer of Blood's prover for a sample, to change it.
fn profile(sample: &str) -> Value {
    let text = std::fs::read_to_string(samples().join(sample).join("answers/0.0.24/profile.json")).expect("a kept answer");
    serde_json::from_str(&text).expect("JSON")
}

fn says(answer: &Value, status: i32) -> Result<Said, Silent> {
    Ok(Said { status, out: answer.to_string(), err: String::new() })
}

/// What each sample has to give, with the exit status.
fn right(sample: &str) -> (Vec<Short>, u8) {
    let pages = [("pages.count", Partial, Some(Open)), ("pages.first", Open, Some(Open)), ("pages.twice", Open, Some(Open)), ("pages.sheets", Partial, None)];
    match sample {
        // Its test fails, which is no matter of the prover's. It has nothing to prove.
        "broken" => (expected(&[("broken.two", Partial, None)]), 0),
        "forms" => (
            expected(&[
                ("forms.Line.size", Unknown, Some(Unknown)),
                ("forms.Line.total", Open, Some(Open)),
                ("forms.hidden", Open, Some(Open)),
                ("forms.seen", Partial, None),
                ("forms.tell", Unknown, Some(Unknown)),
                ("forms.odd", Partial, Some(Proved)),
                ("forms.half", Partial, Some(Proved)),
                ("forms.more.next", Open, Some(Open)),
                ("forms.more.seen", Open, Some(Open)),
            ]),
            1,
        ),
        "hidden" => (
            expected(&[
                ("hidden.Heavy.twice", Unknown, Some(Unknown)),
                ("hidden.Row.weight", Unknown, Some(Unknown)),
                ("hidden.through", Partial, Some(Open)),
                ("hidden.generic", Unknown, Some(Unknown)),
                ("hidden.plain", Open, Some(Open)),
                ("hidden.Meter.Plain.read", Unknown, Some(Unknown)),
                ("hidden.metered", Unknown, Some(Unknown)),
            ]),
            1,
        ),
        "impls" => (expected(&[("impls.Row.weight", Unknown, Some(Unknown)), ("impls.plain", Open, Some(Open))]), 1),
        // `wrong` is `pages` with a test that fails.
        "pages" | "wrong" => (expected(&pages), 1),
        "pick" => (expected(&[("pick.first_or", Unknown, Some(Unknown)), ("pick.same", Unknown, Some(Unknown)), ("pick.third", Open, Some(Open))]), 1),
        // Blood's prover says that it failed, and means that there was nothing to prove.
        "plain" => (expected(&[("plain.same", Partial, None)]), 0),
        // It doesn't compile. The function is listed all the same.
        "refused" => (expected(&[("refused.one", Unknown, Some(Unknown))]), 1),
        other => panic!("no sample {other}"),
    }
}

#[test]
fn each_function_gets_what_blood_said_about_it() {
    for sample in SAMPLES {
        for version in versions(sample) {
            let (package, blood) = kept(sample, &version);
            assert_eq!(said(&blood, &package), right(sample), "{sample} with Blood {version}");
        }
    }
}

/// The whole report of each sample is kept in `verdicts.json`, so that a change in any word of it shows.
/// `BOX_KEEP=1 cargo test` writes these files anew, and then the change is to be read before it is committed.
#[test]
fn a_report_stays_as_it_is() {
    for sample in SAMPLES {
        for version in versions(sample) {
            let (package, blood) = kept(sample, &version);
            let made = verdicts::of(&blood, &package).expect("a report").verdicts.write();
            let file = samples().join(sample).join("verdicts.json");
            if std::env::var_os("BOX_KEEP").is_some() && version == "0.0.24" {
                std::fs::write(&file, &made).expect("to write the report");
            }
            let kept = std::fs::read_to_string(&file).unwrap_or_else(|error| panic!("{}: {error}", file.display()));
            assert_eq!(made, kept, "{sample} with Blood {version}");
        }
    }
}

#[test]
fn no_function_is_ever_called_proved() {
    for sample in SAMPLES {
        let (package, blood) = kept(sample, "0.0.24");
        let outcome = verdicts::of(&blood, &package).expect("a report");
        for each in &outcome.verdicts.functions {
            assert_ne!(each.verdict, Proved, "{sample}: {}", each.function);
            assert!(!each.why.is_empty(), "{sample}: {} has no reason", each.function);
        }
    }
}

#[test]
fn a_report_for_a_registry_is_what_its_own_checker_writes() {
    for sample in SAMPLES {
        for version in versions(sample) {
            let (package, blood) = kept(sample, &version);
            let made = match report::look(&blood, &package) {
                Ok(found) => report::dump(&found),
                Err(Stop::Refused(why)) => format!("Refused: {why}"),
                Err(Stop::Unavailable(why)) => format!("No answer: {why}"),
            };
            let file = samples().join(sample).join(format!("report-{version}.txt"));
            assert_eq!(made, std::fs::read_to_string(&file).expect("the registry's report"), "{sample} with Blood {version}");
        }
    }
}

/// A folder of source in forms that are easy to read wrongly. `expected.json` there is what the registry's checker reads.
fn reading() -> Package {
    Package::read(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/reading")).expect("a package")
}

#[test]
fn the_source_is_read_as_the_registry_s_checker_reads_it() {
    let package = reading();
    let read = json!({"unread": report::unread(&package).expect("the functions"), "contracts": report::contracts(&package).expect("the contracts")});
    let expected = std::fs::read_to_string(package.folder.join("expected.json")).expect("what the registry's checker reads");
    assert_eq!(report::dump(&read), expected);
}

/// A function that Blood's prover passes over has one name, in the report for a registry and in the verdicts.
#[test]
fn a_method_has_the_same_name_wherever_box_writes_it() {
    let mut packages = vec![reading()];
    packages.extend(SAMPLES.map(|sample| kept(sample, "0.0.24").0));
    for package in packages {
        let listed = report::unread(&package).expect("the functions");
        let mut for_registry: Vec<(String, String)> =
            listed.iter().map(|each| (each["file"].as_str().unwrap().to_string(), each["name"].as_str().unwrap().to_string())).collect();
        let is_passed_over =
            |each: &&verdicts::Found| each.declared.inside.as_ref().is_some_and(|holder| ["impl", "trait", "layer"].contains(&holder.kind.as_str()));
        let found = verdicts::scan(&package).expect("the functions");
        let mut in_verdicts: Vec<(String, String)> = found.iter().filter(is_passed_over).map(|each| (each.file.clone(), each.name.clone())).collect();
        for_registry.sort();
        in_verdicts.sort();
        assert_eq!(in_verdicts, for_registry, "{}", package.name);
    }
    let names: Vec<String> =
        verdicts::scan(&reading()).expect("the functions").into_iter().filter(|each| each.file == "shapes.blood").map(|each| each.name).collect();
    let right = [
        "shapes.Heavy.twice",
        "shapes.Row.Heavy.weight",
        "shapes.Row.Wide.weight",
        "shapes.Slab<T>.weight",
        "shapes.Row.bare",
        "shapes.half",
        "shapes.implement",
        "shapes.quiet",
        "shapes.Row.total",
        "shapes.more.Meter.Plain.read",
        "shapes.more.Meter.Twice.read",
        "shapes.more.next",
        "shapes.more.told",
    ];
    assert_eq!(names, right);
}

#[test]
fn compiler_sites_distinguish_unlisted_from_empty_and_name_every_retained_check() {
    let check_sample = |sample| {
        let (package, blood) = kept(sample, "0.0.24");
        check::check(&blood, &package.folder, None).unwrap().site_report()
    };
    let pages = check_sample("pages");
    let sites = &pages["functions"][0]["compiler_sites"];
    assert_eq!(sites["status"], "listed");
    let items = sites["items"].as_array().unwrap();
    assert_eq!(items.len(), 4);
    for (i, item) in items.iter().enumerate() {
        assert_eq!(item["index"], i);
        assert_eq!(item["fn_name"], "pages.count");
        assert_eq!(item["file"], "pages.blood");
        assert_eq!(item["located"], true);
        assert_eq!(item["looped"], false);
        assert_eq!(item["proved"], i != 2);
        assert_eq!(item["status"], if i == 2 { "retained" } else { "proved" });
        assert_eq!(item["stop"], if i == 2 { json!(0) } else { Value::Null });
    }
    assert_eq!(items[2]["what"], "int_add");
    assert_eq!((items[2]["line"].as_u64(), items[2]["col"].as_u64()), (Some(9), Some(42)));
    let empty = &pages["functions"][3]["compiler_sites"];
    assert_eq!(empty["status"], "listed");
    assert_eq!(empty["items"], json!([]));
    let hidden = check_sample("hidden");
    let metered = hidden["functions"].as_array().unwrap().iter().find(|f| f["function"] == "hidden.metered").unwrap();
    let omitted = &metered["compiler_sites"];
    assert_eq!(omitted["status"], "not_listed");
    assert_eq!(omitted["needs"], json!(["needs { Meter }"]));
    assert!(omitted["items"].is_null() && omitted["reason"]["message"].is_string());
    let refused = check_sample("refused");
    let absent = &refused["functions"][0]["compiler_sites"];
    assert_eq!(absent["status"], "not_checked");
    assert!(absent["items"].is_null());
    assert_eq!(absent["reason"]["cause"], "Blood refuses the package");
}

#[test]
fn unknown_site_kinds_never_earn_site_verdicts() {
    let mut changed = profile("pages");
    changed["defs"][0]["sites"][0]["what"] = json!("NewKind");
    let (package, kept) = kept("pages", "0.0.24");
    let report = check::check(&Changed { kept, command: "profile", instead: says(&changed, 0) }, &package.folder, None).unwrap().site_report();
    let row = &report["functions"][0];
    assert!(row["checks"].is_null());
    let sites = &row["compiler_sites"];
    assert_eq!(sites["status"], "unsupported");
    assert_eq!(sites["reason"]["cause"], verdicts::STRANGE);
    assert_eq!(sites["items"][0]["what"], "NewKind");
    assert!(sites["items"].as_array().unwrap().iter().all(|i| i["status"] == "unknown" && i["stop"].is_null()));
}

#[test]
fn what_blood_requires_and_ensures_is_said() {
    let (package, blood) = kept("pages", "0.0.24");
    let outcome = verdicts::of(&blood, &package).expect("a report");
    let count = &outcome.verdicts.functions[0];
    assert_eq!((count.function.as_str(), count.line), ("pages.count", 4));
    assert_eq!(count.given, ["requires size > 0"]);
    // One check of four is left, with its place. The `ensures` is a reason by itself, since Blood's prover says nothing of it.
    let places: Vec<(u64, &str)> = count.why.iter().map(|why| (why.line, why.cause.as_str())).collect();
    assert_eq!(places, [(9, "the check of an addition stays in the program"), (6, "an `ensures` that Blood's prover doesn't report on")]);
    assert!(count.why[0].message.contains("at line 9, column 42"), "{}", count.why[0].message);
    assert!(count.why[1].message.starts_with("`ensures { n => n >= rows / size }`"), "{}", count.why[1].message);
}

#[test]
fn a_function_that_the_prover_passes_over_says_why() {
    let (package, blood) = kept("hidden", "0.0.24");
    let outcome = verdicts::of(&blood, &package).expect("a report");
    let cause = |name: &str| outcome.verdicts.functions.iter().find(|each| each.function == name).map(|each| each.why[0].cause.clone()).expect(name);
    assert_eq!(cause("hidden.Row.weight"), "a function inside an `impl`, which Blood's prover doesn't list");
    assert_eq!(cause("hidden.Heavy.twice"), "a function inside a `trait`, which Blood's prover doesn't list");
    assert_eq!(cause("hidden.Meter.Plain.read"), "a function inside a `layer`, which Blood's prover doesn't list");
    assert_eq!(cause("hidden.generic"), "a function with type parameters, which Blood's prover skips");
    assert_eq!(cause("hidden.metered"), "a function that Blood's prover left out");
}

#[test]
fn a_package_that_blood_refuses_lists_its_functions_with_the_reason() {
    let (package, blood) = kept("refused", "0.0.24");
    let outcome = verdicts::of(&blood, &package).expect("a report");
    assert_eq!(outcome.status, 1);
    let why = &outcome.verdicts.functions[0].why[0];
    assert_eq!(why.cause, "Blood refuses the package");
    assert!(why.message.contains("expected `u64`, found `str`") && !why.message.contains('\n'), "{}", why.message);
    assert!(outcome.said.expect("what went wrong").starts_with("Blood refuses the package: [check] rejected type_mismatch"));
}

#[test]
fn without_an_answer_every_function_is_listed_and_the_status_is_2() {
    let silent = [
        ("check", Err(Silent::Missing("Box can't run `blood`.".to_string())), "Blood gave no answer"),
        ("check", Err(Silent::Late(300)), "Blood gave no answer"),
        ("check", says(&json!({"ok": true}), 137), "Blood gave no answer"),
        ("check", says(&json!({}), 0), "Blood gave no answer"),
        ("map", Err(Silent::Late(300)), "Blood gave no list of its functions"),
        ("profile", Err(Silent::Late(300)), "Blood's prover gave no result"),
        ("profile", says(&json!({"schema_version": 2, "ok": true, "defs": []}), 0), "Blood's prover gave no result"),
        ("profile", says(&json!({"schema_version": 1, "ok": false, "message": "It broke."}), 1), "Blood's prover gave no result"),
        ("profile", Ok(Said { status: 139, out: String::new(), err: "It fell over.".to_string() }), "Blood's prover gave no result"),
    ];
    for (command, instead, cause) in silent {
        let (package, kept) = kept("pages", "0.0.24");
        let outcome = verdicts::of(&Changed { kept, command, instead }, &package).expect("a report");
        assert_eq!(outcome.status, 2, "{command}");
        let all: Vec<(&str, Verdict, &str)> =
            outcome.verdicts.functions.iter().map(|each| (each.function.as_str(), each.verdict, each.why[0].cause.as_str())).collect();
        let names = ["pages.count", "pages.first", "pages.twice", "pages.sheets"];
        assert_eq!(all, names.map(|name| (name, Unknown, cause)), "{command}");
        assert!(outcome.said.is_some());
    }
}

#[test]
fn a_function_that_blood_names_and_box_doesn_t_find_stops_the_report() {
    let mut changed = profile("pages");
    changed["defs"][0]["name"] = json!("pages.gone");
    let (package, kept) = kept("pages", "0.0.24");
    let stopped = verdicts::of(&Changed { kept, command: "profile", instead: says(&changed, 0) }, &package).expect_err("no report");
    assert!(stopped.0.contains("`pages.gone` in pages.blood"), "{}", stopped.0);
}

#[test]
fn a_list_that_leaves_a_check_out_is_no_answer() {
    // With the check that stays in `pages.first` gone from the list, that function would look done. Blood's own counts show it.
    let mut changed = profile("pages");
    changed["defs"][1]["sites"] = json!([]);
    let (package, kept) = kept("pages", "0.0.24");
    let outcome = verdicts::of(&Changed { kept, command: "profile", instead: says(&changed, 0) }, &package).expect("a report");
    assert_eq!(outcome.status, 2);
    assert!(outcome.verdicts.functions.iter().all(|each| each.verdict == Unknown && each.why[0].cause == "Blood's prover gave no result"));
    let said = outcome.said.expect("what went wrong");
    assert!(said.contains("as the number of checks that it left in the program in pages.first, and lists 0"), "{said}");
}

#[test]
fn a_kind_of_check_that_box_doesn_t_know_is_no_verdict() {
    let mut changed = profile("pages");
    changed["defs"][0]["sites"][0]["what"] = json!("NewKind");
    let (package, kept) = kept("pages", "0.0.24");
    let outcome = verdicts::of(&Changed { kept, command: "profile", instead: says(&changed, 0) }, &package).expect("a report");
    let count = &outcome.verdicts.functions[0];
    assert_eq!((count.verdict, count.asked[0].verdict), (Unknown, Unknown));
    assert_eq!(count.why[0].cause, "a kind of check that this Box doesn't know");
    assert!(count.why[0].message.contains("`NewKind` at line 8, column 17"), "{}", count.why[0].message);
}

#[test]
fn a_check_without_a_place_is_shown_at_its_function() {
    let mut changed = profile("pages");
    let site = &mut changed["defs"][1]["sites"][0];
    (site["line"], site["col"], site["located"]) = (json!(0), json!(0), json!(false));
    let (package, kept) = kept("pages", "0.0.24");
    let outcome = verdicts::of(&Changed { kept, command: "profile", instead: says(&changed, 0) }, &package).expect("a report");
    let first = &outcome.verdicts.functions[1];
    assert_eq!((first.function.as_str(), first.verdict, first.why[0].line), ("pages.first", Open, first.line));
    assert!(first.why[0].message.contains("a multiplication for which Blood gives no place"), "{}", first.why[0].message);
}

#[test]
fn the_functions_of_a_file_are_listed_for_an_editor() {
    let listed = cli::outline(&samples().join("hidden/hidden.blood"), None).expect("a list");
    assert_eq!((listed["format"].as_str(), listed["proof"].as_bool(), listed["file"].as_str()), (Some("box-functions-1"), Some(false), Some("hidden.blood")));
    let all: Vec<(&str, &str, &str)> = listed["functions"]
        .as_array()
        .expect("functions")
        .iter()
        .map(|each| (each["id"].as_str().unwrap(), each["name"].as_str().unwrap(), each["shown"].as_str().unwrap()))
        .collect();
    let right = [
        ("hidden.Heavy.twice", "twice", "Heavy.twice"),
        ("hidden.Row.weight", "weight", "Row.weight"),
        ("hidden.through", "through", "through"),
        ("hidden.generic", "generic", "generic"),
        ("hidden.plain", "plain", "plain"),
        ("hidden.Meter.Plain.read", "read", "Meter.Plain.read"),
        ("hidden.metered", "metered", "metered"),
    ];
    assert_eq!(all, right);
    // The ids are the names in the report on the package, so that an editor can put each verdict on its function.
    let (package, blood) = kept("hidden", "0.0.24");
    let (said, _) = said(&blood, &package);
    assert_eq!(said.iter().map(|each| each.0.as_str()).collect::<Vec<_>>(), right.map(|each| each.0));
    // A place is in bytes of the file, and the name is where it says.
    let text = std::fs::read_to_string(samples().join("hidden/hidden.blood")).expect("the file");
    let through = &listed["functions"][2];
    let (from, to) = (through["nameBytes"][0].as_u64().unwrap() as usize, through["nameBytes"][1].as_u64().unwrap() as usize);
    assert_eq!(&text[from..to], "through");
    let (from, to) = (through["bytes"][0].as_u64().unwrap() as usize, through["bytes"][1].as_u64().unwrap() as usize);
    assert_eq!(&text[from..to], "pub fn through(xs: Vec<u64>) -> Vec<u64> { xs.map { x => x + 8 } }");
}

#[test]
fn text_that_is_not_saved_yet_is_read_in_place_of_the_file() {
    let file = samples().join("plain/plain.blood");
    let full = std::path::absolute(&file).expect("a path").to_string_lossy().into_owned();
    let visible = json!({full: "namespace plain\n\npub fn other(n: u64) -> u64 { n }\n"});
    let listed = cli::outline(&file, Some(&visible)).expect("a list");
    assert_eq!(listed["functions"][0]["id"], "plain.other");
    assert_eq!(cli::outline(&file, None).expect("a list")["functions"][0]["id"], "plain.same");
}

#[test]
fn a_blood_that_box_was_not_tried_with_gets_no_verdict() {
    let (package, mut blood) = kept("pages", "0.0.24");
    let line = std::env::temp_dir().join(format!("box-test-{}-version.txt", std::process::id()));
    std::fs::write(&line, "blood 0.0.27 (store vintage #1)\n").expect("to write");
    blood.version = line.clone();
    let outcome = verdicts::of(&blood, &package).expect("a report");
    let _ = std::fs::remove_file(line);
    assert_eq!((outcome.status, outcome.blood.as_deref()), (2, Some("blood 0.0.27 (store vintage #1)")));
    assert_eq!(outcome.verdicts.functions.len(), 4);
    assert!(outcome.verdicts.functions.iter().all(|each| each.verdict == Unknown && each.why[0].cause == verdicts::UNTRIED));
    assert!(outcome.beside.iter().all(|each| each.sentence == verdicts::UNTRIED && each.stops.is_empty()));
    let said = outcome.said.expect("why");
    assert!(
        said.contains("`blood --version` says `blood 0.0.27 (store vintage #1)`, and this Box was tried with Blood 0.0.24, 0.0.25, 0.0.26, 0.0.28 and 0.0.29."),
        "{said}"
    );
    // The versions that it was tried with are those whose answers are kept here.
    assert_eq!(versions("forms"), verdicts::TRIED);
    assert_eq!(verdicts::version("blood 0.0.25 (store vintage #e480e909)"), Some("0.0.25"));
    assert_eq!((verdicts::version("bleed 1"), verdicts::version("")), (None, None));
}

#[test]
fn each_function_has_a_line_that_says_its_verdict() {
    let sentences = |sample: &str| {
        let (package, blood) = kept(sample, "0.0.24");
        let outcome = verdicts::of(&blood, &package).expect("a report");
        // The reasons that name a check which stays in the program are those that end by saying so.
        for (each, beside) in outcome.verdicts.functions.iter().zip(&outcome.beside) {
            let stays: Vec<usize> = (0..each.why.len()).filter(|at| each.why[*at].message.ends_with(verdicts::STAYS)).collect();
            assert_eq!(beside.stops, stays, "{sample}: {}", each.function);
        }
        outcome.verdicts.functions.iter().map(|each| each.function.clone()).zip(outcome.beside.into_iter().map(|each| each.sentence)).collect::<Vec<_>>()
    };
    let pages = [
        ("pages.count", "Blood proved 3 of 4 checks in advance, and 1 can stop the program"),
        ("pages.first", "Blood didn't prove its 1 check, which can stop the program"),
        ("pages.twice", "Blood didn't prove its 1 check, which can stop the program"),
        ("pages.sheets", "Blood lists no check in it"),
    ];
    assert_eq!(sentences("pages"), pages.map(|(name, sentence)| (name.to_string(), sentence.to_string())));
    let forms = sentences("forms");
    let of = |name: &str| forms.iter().find(|each| each.0 == name).map(|each| each.1.as_str()).expect(name);
    // A function with nothing left to prove says what becomes of its contract, if it has one.
    assert_eq!(of("forms.odd"), "Blood proved its 1 check in advance, and checks its contract while the program runs");
    assert_eq!(of("forms.half"), "Blood proved its 1 check in advance");
    assert_eq!(of("forms.Line.size"), "Blood's prover reads no function inside an `impl`");
    assert_eq!(of("forms.tell"), "Blood's prover left it out");
    let refused = sentences("refused");
    assert_eq!(refused[0].1, "Blood refuses the package");
}

#[test]
fn a_contract_is_the_head_and_the_clauses_word_for_word() {
    let folder = copy_of("pages", "contract");
    let promise = |name: &str| {
        let found = verdicts::scan(&Package::read(&folder).expect("a package")).expect("the functions");
        found.iter().find(|each| each.name == name).expect(name).promise()
    };
    let rules = ["requires size > 0", "ensures { n => n >= rows / size }"];
    let signature = "pub fn count(rows: u64, size: u64) -> u64";
    let digest = approved::digest(&json!({"function": "pages.count", "signature": signature, "rules": rules}));
    let first = promise("pages.count").expect("a contract");
    assert_eq!(first, json!({"digest": digest, "signature": signature, "rules": rules}));
    // A function that states no `requires` and no `ensures` has nothing that Blood holds it to.
    assert_eq!(promise("pages.first"), None);
    let source = std::fs::read_to_string(folder.join("pages.blood")).expect("the source");
    let write = |text: String| std::fs::write(folder.join("pages.blood"), text).expect("to write");
    // Comments and white space are no part of it, and neither is the body.
    write(source.replace("    requires size > 0\n", "  requires   size > 0 // never zero\n").replace("whole + 1", "1 + whole"));
    assert_eq!(promise("pages.count"), Some(first.clone()));
    // Every word of the head and of each clause is.
    for (from, to) in [("ensures { n => n >= rows / size }", "ensures { n => n > rows / size }"), ("size: u64", "size: u32"), ("    requires size > 0\n", "")] {
        assert!(source.contains(from));
        write(source.replace(from, to));
        let changed = promise("pages.count").expect("a contract");
        assert_ne!(changed["digest"], first["digest"], "{from}");
    }
    // With both clauses gone, there is no contract.
    write(source.replace("    requires size > 0\n", "").replace("    ensures { n => n >= rows / size }\n", ""));
    assert_eq!(promise("pages.count"), None);
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn a_review_distinguishes_spaces_inside_blood_strings() {
    let folder = copy_of("pages", "literal-review");
    let file = folder.join("approved.json");
    let read = |text: &str, reviewed: bool| {
        std::fs::write(folder.join("pages.blood"), text).unwrap();
        check::inventory(&folder, reviewed.then_some(file.as_path()), reviewed).unwrap()
    };
    let source = r#"namespace pages
pub fn admit(name: str) -> u64
    requires name == "Morro Bay"
    ensures { n => n == 1 }
{ 1 }
"#;
    let first = read(source, false).found[0].promise().unwrap();
    let approve = |digest: &Value| {
        let entry = json!({"file":"pages.blood", "function":"pages.admit", "digest":digest});
        let approved = json!({"format":"approved-rules-1", "tool":"box", "rules":[entry]});
        std::fs::write(&file, approved.to_string()).unwrap();
    };
    // The old reader gave both versions the digest of the first. A previous approval is ambiguous.
    let old = approved::digest(&json!({"function":"pages.admit", "signature":first["signature"], "rules":first["rules"]}));
    approve(&json!(old));
    assert_eq!(read(source, true).status(), 1);
    approve(&first["digest"]);
    assert_eq!(read(&source.replace("requires name", "requires    name").replace("== 1 }", "== 1 } // fine"), true).status(), 0);
    let changed = read(&source.replace("Morro Bay", "Morro  Bay"), true);
    assert_eq!(changed.status(), 1);
    assert_eq!(changed.report()["approvals"][0]["standing"], "changed");
    assert_eq!(changed.found[0].promise().unwrap()["rules"][0], r#"requires name == "Morro  Bay""#);
    approve(&changed.found[0].promise().unwrap()["digest"]);
    assert_eq!(read(source, true).status(), 1);
    let raw = r##"r#"a " } requires //  b"#"##;
    let string = source.replace(r#""Morro Bay""#, raw);
    let promise = read(&string, false).found[0].promise().unwrap();
    assert_eq!(promise["rules"], json!([format!("requires name == {raw}"), "ensures { n => n == 1 }"]));
    approve(&promise["digest"]);
    assert_eq!(read(&string.replace("//  b", "// b"), true).status(), 1);
    let default = source.replace("name: str", r#"name: str = "a b""#);
    let promise = read(&default, false).found[0].promise().unwrap();
    approve(&promise["digest"]);
    assert_eq!(read(&default.replace("a b", "a  b"), true).status(), 1);
    let post = source.replace("n == 1", r#"n == 1 && name == "a b""#);
    let promise = read(&post, false).found[0].promise().unwrap();
    approve(&promise["digest"]);
    assert_eq!(read(&post.replace("a b", "a  b"), true).status(), 1);
    let _ = std::fs::remove_dir_all(folder);
}

/// What `box check --json` writes for each sample is kept in `check.json`, so that a change in any word of it shows.
/// `BOX_KEEP=1 cargo test` writes these files anew, and then the change is to be read before it is committed.
#[test]
fn a_check_for_an_editor_stays_as_it_is() {
    for sample in SAMPLES {
        for version in versions(sample) {
            let (package, blood) = kept(sample, &version);
            let checked = check::check(&blood, &package.folder, None).expect("a check");
            assert_eq!(checked.status(), right(sample).1, "{sample}");
            let mut made = checked.report();
            // Only the line about Blood differs from one version to the next.
            let line = std::fs::read_to_string(samples().join(format!("blood-{version}.txt"))).expect("a kept version");
            assert_eq!(made["blood"], json!(line.trim()), "{sample}");
            made["blood"] = json!("blood 0.0.24 (store vintage #e480e909)");
            let made = serde_json::to_string_pretty(&made).expect("JSON") + "\n";
            let file = samples().join(sample).join("check.json");
            if std::env::var_os("BOX_KEEP").is_some() && version == "0.0.24" {
                std::fs::write(&file, &made).expect("to write the check");
            }
            let kept = std::fs::read_to_string(&file).unwrap_or_else(|error| panic!("{}: {error}", file.display()));
            assert_eq!(made, kept, "{sample} with Blood {version}");
        }
    }
}

#[test]
fn a_check_names_the_files_that_it_is_about() {
    let (package, blood) = kept("pages", "0.0.24");
    let report = check::check(&blood, &package.folder, None).expect("a check").report();
    assert_eq!((report["format"].as_str(), report["said"].as_str()), (Some("box-check-1"), None));
    let sources = report["sources"].as_object().expect("sources");
    assert_eq!(sources.keys().collect::<Vec<_>>(), ["package.blood", "pages.blood", "pages_tests.blood"]);
    let bytes = std::fs::read(package.folder.join("pages.blood")).expect("the file");
    assert_eq!(sources["pages.blood"], json!(check::sha256(&bytes)));
    // The verdicts in it are a whole report, which any reader of that form takes.
    let verdicts = grotto_verdicts::Verdicts::from_value(&report["verdicts"]).expect("a report of verdicts");
    assert_eq!(verdicts.functions.len(), report["functions"].as_array().expect("functions").len());
    for (verdict, more) in verdicts.functions.iter().zip(report["functions"].as_array().expect("functions")) {
        assert_eq!((more["file"].as_str(), more["function"].as_str()), (Some(verdict.file.as_str()), Some(verdict.function.as_str())));
    }
}

/// Box compares approved contracts as the cases say that every tool shares.
#[test]
fn approved_contracts_are_compared_as_the_shared_cases_say() {
    let all: Value = serde_json::from_str(include_str!("../../editors/core/test/cases/approved-rules-1.json")).expect("the cases");
    // The cases name `src/a.x` as checked. So the package is the folder `src`, and the file of approved rules is above it.
    let folder = std::env::temp_dir().join(format!("box-test-{}-cases", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(folder.join("src")).expect("a folder");
    std::fs::write(folder.join("src/package.blood"), "Package { name: \"a\" }\n").expect("a file");
    std::fs::write(folder.join("src/a.blood"), "").expect("a file");
    for other in all["other"].as_array().expect("other") {
        std::fs::write(folder.join(other.as_str().expect("a name").replace(".x", ".blood")), "").expect("a file");
    }
    let package = Package::read(&folder.join("src")).expect("a package");
    let mut now = check::Digests::new();
    for (file, functions) in all["now"].as_object().expect("now") {
        let file = file.strip_prefix("src/").expect("a file of the package").replace(".x", ".blood");
        for (function, digest) in functions.as_object().expect("functions") {
            now.insert((file.clone(), function.clone()), digest.as_str().expect("a digest").to_string());
        }
    }
    let cases = all["cases"].as_array().expect("cases");
    assert!(cases.len() > 10);
    for case in cases {
        let or = |key: &str, usual: &str| case.get(key).cloned().unwrap_or(json!(usual));
        let approved = json!({"format": or("format", "approved-rules-1"), "tool": or("tool", "box"), "rules": case["rules"]});
        let path = folder.join("box-approvals.json");
        std::fs::write(&path, approved.to_string().replace(".x\"", ".blood\"")).expect("to write");
        let found = check::compare(&path, &package, &now).ok().map(|found| found.iter().map(|each| json!(each.standing.word())).collect::<Vec<_>>());
        assert_eq!(found, case["standings"].as_array().cloned(), "{}", case["why"]);
        assert_eq!(found.is_none(), case.get("refused").is_some(), "{}", case["why"]);
    }
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn a_contract_that_changed_fails_a_check_that_would_pass() {
    // Blood has nothing to prove in `plain`, so its check passes. It doesn't with a contract that was approved and is gone.
    let folder = copy_of("plain", "held");
    let (_, blood) = kept("plain", "0.0.24");
    let approvals = folder.join("box-approvals.json");
    let rules = |rules: Value| std::fs::write(&approvals, json!({"format": "approved-rules-1", "tool": "box", "rules": rules}).to_string()).expect("to write");
    rules(json!([]));
    assert_eq!(check::check(&blood, &folder, Some(approvals.as_path())).expect("a check").status(), 0);
    rules(json!([{"file": "plain.blood", "function": "plain.same", "digest": "d"}]));
    let checked = check::check(&blood, &folder, Some(approvals.as_path())).expect("a check");
    assert_eq!((checked.outcome.status, checked.status()), (0, 1));
    assert_eq!(check::standing(&checked.approvals[0]), "The contract of `plain.same` in plain.blood was approved and is gone.");
    assert_eq!(checked.report()["approvals"], json!([{"file": "plain.blood", "function": "plain.same", "standing": "gone"}]));
    // A file that is something else is no answer, and neither is one that isn't there.
    std::fs::write(&approvals, "{}").expect("to write");
    let refused = check::check(&blood, &folder, Some(approvals.as_path())).expect_err("no check");
    assert_eq!(refused.0, "box-approvals.json has no rules that were approved for `box`.");
    assert!(check::check(&blood, &folder, Some(folder.join("none.json").as_path())).expect_err("no check").0.starts_with("Box can't read "));
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn a_stopped_process_cannot_leave_a_successful_registry_report() {
    for command in ["check", "map", "test", "profile"] {
        let (package, kept) = kept("pages", "0.0.24");
        let name = if command == "test" { "test-native" } else { command };
        let out = std::fs::read_to_string(kept.answers.join(format!("{name}.json"))).unwrap();
        let blood = Changed { kept, command, instead: Ok(Said { status: 137, out, err: String::new() }) };
        assert!(matches!(report::look(&blood, &package), Err(Stop::Unavailable(why)) if why.contains("137")), "{command}");
    }
}

#[test]
fn an_unreadable_test_run_is_not_a_run_with_no_tests() {
    let incomplete = json!({"ok":true,"picked":1,"passed":0,"failed":0,"refused":0,"cached":0,"choices":[]});
    for instead in [
        says(&json!({"ok": true}), 1),
        says(&json!({"ok": true}), 0),
        says(&incomplete, 0),
        says(&json!({}), 0),
        Ok(Said { status: 0, out: "{".into(), err: String::new() }),
    ] {
        let (package, kept) = kept("pages", "0.0.24");
        let blood = Changed { kept, command: "test", instead };
        assert!(matches!(report::look(&blood, &package), Err(Stop::Unavailable(_))));
    }
}

/// The registry's checker refuses an answer of the prover whose counts don't agree with its list, and takes an answer that
/// Blood refused for none. `tests/changed` has such answers for the sample `pages`, each with what that checker makes of it.
#[test]
fn a_changed_answer_of_the_prover_is_reported_as_the_registry_s_checker_does() {
    for case in ["short", "moved", "refused"] {
        let changed = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/changed").join(case);
        let (package, kept) = kept("pages", "0.0.24");
        let out = std::fs::read_to_string(changed.join("profile.json")).expect("the changed answer");
        let blood = Changed { kept, command: "profile", instead: Ok(Said { status: 0, out, err: String::new() }) };
        let made = match report::look(&blood, &package) {
            Ok(found) => report::dump(&found),
            Err(Stop::Refused(why)) => format!("Refused: {why}"),
            Err(Stop::Unavailable(why)) => format!("No answer: {why}"),
        };
        assert_eq!(made, std::fs::read_to_string(changed.join("report.txt")).expect("the registry's report"), "{case}");
    }
}

/// The program itself, with a script in place of Blood that gives the kept answers.
#[cfg(unix)]
mod program {
    use super::*;
    use crate::common::{run, text};
    use std::path::{Path, PathBuf};
    use std::process::Command;

    #[test]
    fn it_writes_the_verdicts_and_ends_with_the_status() {
        for sample in SAMPLES {
            let folder = samples().join(sample);
            let ended = run(&["verdicts", &folder.to_string_lossy()], sample, "0.0.24");
            let kept = std::fs::read_to_string(folder.join("verdicts.json")).expect("the kept report");
            assert_eq!(text(&ended.stdout), kept, "{sample}");
            assert_eq!(ended.status.code(), Some(i32::from(right(sample).1)), "{sample}: {}", text(&ended.stderr));
            let refused = sample == "refused";
            assert_eq!(text(&ended.stderr).starts_with("box: Blood refuses the package: "), refused, "{sample}: {}", text(&ended.stderr));
        }
    }

    #[test]
    fn it_checks_a_package_for_an_editor_and_ends_with_the_status() {
        for sample in SAMPLES {
            let folder = samples().join(sample);
            let ended = run(&["check", &folder.to_string_lossy(), "--json"], sample, "0.0.24");
            let kept = std::fs::read_to_string(folder.join("check.json")).expect("the kept check");
            assert_eq!(text(&ended.stdout), kept, "{sample}");
            assert_eq!(ended.status.code(), Some(i32::from(right(sample).1)), "{sample}: {}", text(&ended.stderr));
            assert_eq!(text(&ended.stderr).starts_with("box: Blood refuses the package: "), sample == "refused", "{sample}: {}", text(&ended.stderr));
        }
    }

    #[test]
    fn it_checks_a_package_for_a_person() {
        let folder = samples().join("pages");
        let ended = run(&["check", &folder.to_string_lossy()], "pages", "0.0.24");
        let right = "pages 0.1.0, as blood 0.0.24 (store vintage #e480e909) reads it
pages.blood
  ! pages.count   Blood proved 3 of 4 checks in advance, and 1 can stop the program
      Blood didn't prove that the check of an addition at line 9, column 42 can't fail.
  ✗ pages.first   Blood didn't prove its 1 check, which can stop the program
      Blood didn't prove that the check of a multiplication at line 13, column 45 can't fail.
  ✗ pages.twice   Blood didn't prove its 1 check, which can stop the program
      Blood didn't prove that the check of an addition at line 15, column 27 can't fail.
  ! pages.sheets  Blood lists no check in it
4 functions · 6 listed checks · 3 proved · 3 at runtime · 1 function with no checks · 0 without an answer.
Blood lists checks of arithmetic and of bounds, and proves nothing else. It checks a `requires` and an `ensures` while the program runs.
";
        assert_eq!((text(&ended.stdout).as_str(), text(&ended.stderr).as_str(), ended.status.code()), (right, "", Some(1)));
    }

    #[test]
    fn sites_are_opt_in_and_preserve_the_review() {
        let at = samples().join("pages");
        let args = ["check", &at.to_string_lossy(), "--sites"];
        let ended = run(&args, "pages", "0.0.24");
        assert_eq!(ended.status.code(), Some(1));
        let mut report: Value = serde_json::from_slice(&ended.stdout).unwrap();
        for f in report["functions"].as_array_mut().unwrap() {
            assert!(f.as_object_mut().unwrap().remove("compiler_sites").is_some());
        }
        let original: Value = serde_json::from_slice(&std::fs::read(at.join("check.json")).unwrap()).unwrap();
        assert_eq!(report, original);
    }

    #[test]
    fn inventory_keeps_every_function_after_character_literals() {
        let folder = copy_of("pages", "character-inventory");
        let approvals = folder.join("approved.json");
        let inventory = |strict: bool| {
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_box"));
            cmd.arg("contracts").arg(&folder).arg("--json").env("BOX_BLOOD", "/nowhere/blood");
            if strict {
                cmd.arg("--require-reviewed").arg(&approvals);
            }
            let out = cmd.output().unwrap();
            assert_eq!(out.status.code(), Some(i32::from(strict)), "{}", text(&out.stderr));
            serde_json::from_slice::<Value>(&out.stdout).unwrap()
        };
        for literal in [r#"'\"'"#, r"'\''", r"'\\'", r"'\n'", "'{'", "'}'", "'['", "')'", r#"'"'"#] {
            let source = r#"namespace pages
pub fn matches(c: u8) -> bool { c == CHARACTER }
pub fn after(x: u8) -> u8
    ensures { r => r == x }
{ x }
pub fn last() -> u8 { 0 }
"#;
            std::fs::write(folder.join("pages.blood"), source.replace("CHARACTER", literal)).unwrap();
            let report = inventory(false);
            let rows = report["functions"].as_array().unwrap();
            let names: Vec<_> = rows.iter().map(|f| (f["function"].as_str().unwrap(), f["line"].as_u64().unwrap())).collect();
            assert_eq!(names, [("pages.matches", 2), ("pages.after", 3), ("pages.last", 6)], "{literal}");
            assert!(rows[0]["promise"].is_null() && rows[2]["promise"].is_null());
            assert_eq!(rows[1]["promise"]["rules"], json!(["ensures { r => r == x }"]));
        }
        std::fs::write(&approvals, r#"{"format":"approved-rules-1","tool":"box","rules":[]}"#).unwrap();
        assert_eq!(inventory(true)["review"]["missing"], json!([{"file":"pages.blood","function":"pages.after"}]));
        let source = r#"namespace pages
pub fn quote(c: u8) -> bool ensures { r => r == (c == '"') } { c == '"' }
pub fn last() -> u8 { 0 }
"#;
        std::fs::write(folder.join("pages.blood"), source).unwrap();
        let report = inventory(false);
        let rows = report["functions"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["promise"]["rules"], json!([r#"ensures { r => r == (c == '"') }"#]));
        assert_eq!(rows[1]["function"], "pages.last");
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn it_lists_the_contracts_and_holds_a_package_to_those_that_were_approved() {
        let folder = copy_of("pages", "approved");
        let (at, approvals) = (folder.to_string_lossy().into_owned(), folder.join("box-approvals.json"));
        let digest = |ended: &std::process::Output| {
            text(&ended.stdout).lines().find_map(|line| line.trim().strip_prefix("digest ").map(str::to_string)).expect("a digest")
        };
        // This asks Blood nothing, so it needs none.
        let contracts = |more: &[&str]| {
            let mut program = Command::new(env!("CARGO_BIN_EXE_box"));
            program.args(["contracts", &at]).args(more).env("BOX_BLOOD", "/nowhere/blood").output().expect("to run box")
        };
        let listed = contracts(&[]);
        let approved = digest(&listed);
        let right = format!(
            "pages.blood\n  pages.count, line 4\n      pub fn count(rows: u64, size: u64) -> u64\n      requires size > 0\n      ensures {{ n => n >= rows / size }}\n      digest {approved}\n1 of 4 functions states a contract.\n"
        );
        assert_eq!((text(&listed.stdout), text(&listed.stderr), listed.status.code()), (right, String::new(), Some(0)));

        let rules =
            |rules: Value| std::fs::write(&approvals, json!({"format": "approved-rules-1", "tool": "box", "rules": rules}).to_string()).expect("to write");
        let file = approvals.to_string_lossy().into_owned();
        let with = ["--approved", file.as_str()];
        let about = |ended: &std::process::Output| {
            text(&ended.stdout).lines().filter(|line| line.starts_with("The contract of ")).map(str::to_string).collect::<Vec<_>>()
        };
        // The contract is the one that was approved. One of a file that Box doesn't read fails nothing, and Box says that it wasn't compared.
        rules(json!([{"file": "pages.blood", "function": "pages.count", "digest": approved}, {"file": "pages_tests.blood", "function": "t", "digest": "d"}]));
        let held = contracts(&with);
        let said = [
            "The contract of `pages.count` in pages.blood is the one that was approved.",
            "The contract of `t` in pages_tests.blood wasn't compared, because its file is no part of what Box read of this package.",
        ];
        assert_eq!((about(&held), held.status.code()), (said.map(str::to_string).to_vec(), Some(0)));
        // `box check` says the same beside the verdicts, which give this package the status 1 by themselves.
        let checked = run(&["check", &at, with[0], with[1]], "pages", "0.0.24");
        assert_eq!((about(&checked), checked.status.code()), (said.map(str::to_string).to_vec(), Some(1)));

        // Somebody takes the `ensures` out, and with it the check that Blood makes of it while the program runs.
        let source = std::fs::read_to_string(folder.join("pages.blood")).expect("the source");
        std::fs::write(folder.join("pages.blood"), source.replace("    ensures { n => n >= rows / size }\n", "")).expect("to write");
        rules(
            json!([{"file": "pages.blood", "function": "pages.count", "digest": approved}, {"file": "pages.blood", "function": "pages.gone", "digest": "d"}]),
        );
        let changed = contracts(&with);
        let said = [
            "The contract of `pages.count` in pages.blood isn't the one that was approved.",
            "The contract of `pages.gone` in pages.blood was approved and is gone.",
        ];
        assert_eq!((about(&changed), changed.status.code()), (said.map(str::to_string).to_vec(), Some(1)));

        // A file that is something else is no answer.
        std::fs::write(&approvals, "{\"format\": \"approved-rules-1\", \"tool\": \"rox\", \"rules\": []}").expect("to write");
        let other = contracts(&with);
        assert_eq!((text(&other.stderr).as_str(), other.status.code()), ("box: box-approvals.json has no rules that were approved for `box`.\n", Some(2)));
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn strict_review_catches_new_changed_missing_and_unchecked_contracts() {
        let folder = copy_of("pages", "strict");
        let approvals = folder.join("approved.json");
        let file = approvals.to_string_lossy();
        let folder_name = folder.to_string_lossy();
        let review = |rules: Value| {
            std::fs::write(&approvals, json!({"format":"approved-rules-1", "tool":"box", "rules":rules}).to_string()).unwrap();
        };
        let inventory = |status: i32| {
            let out = Command::new(env!("CARGO_BIN_EXE_box"))
                .arg("contracts")
                .arg(&folder)
                .args(["--json", "--require-reviewed"])
                .arg(&approvals)
                .env("BOX_BLOOD", "/nowhere/blood")
                .output()
                .unwrap();
            assert_eq!(out.status.code(), Some(status), "{}", text(&out.stderr));
            serde_json::from_slice::<Value>(&out.stdout).unwrap()
        };
        review(json!([]));
        let first = inventory(1);
        assert_eq!(first["format"], "box-contracts-1");
        assert_eq!(first["proof"], false);
        assert_eq!(first["functions"].as_array().unwrap().len(), 4);
        assert_eq!(first["review"], json!({"passed":false,"empty":true,"missing":[{"file":"pages.blood","function":"pages.count"}]}));
        let digest = &first["functions"][0]["promise"]["digest"];
        assert_eq!(digest.as_str().unwrap().len(), 64);
        let entry = json!({"file":"pages.blood","function":"pages.count","digest":digest});
        review(json!([entry]));
        assert_eq!(inventory(0)["review"]["passed"], true);
        // Passing a review cannot turn an arithmetic warning into a proof.
        let checked = run(&["check", &folder_name, "--require-reviewed", &file, "--json"], "pages", "0.0.24");
        assert_eq!(checked.status.code(), Some(1));
        let result: Value = serde_json::from_slice(&checked.stdout).unwrap();
        assert_eq!(result["review"]["passed"], true);
        assert_eq!(result["sources"], first["sources"]);
        assert_eq!(result["functions"][0]["promise"], first["functions"][0]["promise"]);
        assert_eq!(result["functions"][0]["checks"], json!({"proved":3, "remaining":1}));
        assert_eq!(result["functions"][3]["checks"], json!({"proved":0, "remaining":0}));
        review(json!([entry, {"file":"pages_tests.blood","function":"test.ignore","digest":"d"}]));
        assert_eq!(inventory(1)["approvals"][1]["standing"], "not checked");
        review(json!([entry]));
        let source = folder.join("pages.blood");
        let text = std::fs::read_to_string(&source).unwrap();
        std::fs::write(&source, text.replace("size > 0", "size > 1")).unwrap();
        assert_eq!(inventory(1)["approvals"][0]["standing"], "changed");
        std::fs::write(&source, text.replace("fn count(", "fn renamed(")).unwrap();
        let renamed = inventory(1);
        assert_eq!(renamed["approvals"][0]["standing"], "gone");
        assert_eq!(renamed["review"]["missing"][0]["function"], "pages.renamed");
        let bad = run(&["contracts", &folder_name, "--approved", &file, "--require-reviewed", &file], "pages", "0.0.24");
        assert_eq!(bad.status.code(), Some(2));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn an_empty_review_cannot_pass_a_package_even_when_there_are_no_static_checks() {
        let folder = copy_of("plain", "empty");
        let approvals = folder.join("approved.json");
        std::fs::write(&approvals, json!({"format":"approved-rules-1", "tool":"box", "rules":[]}).to_string()).unwrap();
        let check = run(&["check", &folder.to_string_lossy(), "--json", &format!("--require-reviewed={}", approvals.display())], "plain", "0.0.25");
        assert_eq!(check.status.code(), Some(1));
        let result: Value = serde_json::from_slice(&check.stdout).unwrap();
        assert_eq!(result["review"], json!({"passed":false,"empty":true,"missing":[]}));
        let unavailable = Command::new(env!("CARGO_BIN_EXE_box"))
            .arg("check")
            .arg(&folder)
            .args(["--require-reviewed"])
            .arg(approvals)
            .arg("--json")
            .env("BOX_BLOOD", "/nowhere/blood")
            .output()
            .unwrap();
        assert_eq!(unavailable.status.code(), Some(2));
        assert!(serde_json::from_slice::<Value>(&unavailable.stdout).unwrap()["functions"][0]["checks"].is_null());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn it_says_which_blood_is_here() {
        let ended = run(&["setup"], "pages", "0.0.24");
        let right = concat!("box ", env!("CARGO_PKG_VERSION"), "\nblood 0.0.24 (store vintage #e480e909), which is a version that this Box was tried with\n");
        assert_eq!((text(&ended.stdout).as_str(), text(&ended.stderr).as_str(), ended.status.code()), (right, "", Some(0)));
        // Without Blood, it says what is missing.
        let ended = Command::new(env!("CARGO_BIN_EXE_box")).arg("setup").env("BOX_BLOOD", "/nowhere/blood").output().expect("to run box");
        assert_eq!(ended.status.code(), Some(2));
        assert!(text(&ended.stderr).starts_with("box: Box can't run `/nowhere/blood`: "), "{}", text(&ended.stderr));
        assert_eq!(run(&["setup", "more"], "pages", "0.0.24").status.code(), Some(2));
    }

    #[test]
    fn an_option_that_it_does_not_know_is_refused() {
        let folder = samples().join("pages").to_string_lossy().into_owned();
        for words in
            [vec!["check", &folder, "--fast"], vec!["contracts", &folder, "--fast"], vec!["check", &folder, "--approved"], vec!["check", &folder, &folder]]
        {
            let ended = run(&words, "pages", "0.0.24");
            assert_eq!((ended.status.code(), text(&ended.stdout)), (Some(2), String::new()), "{words:?}: {}", text(&ended.stderr));
        }
    }

    #[test]
    fn it_writes_the_report_for_a_registry() {
        for sample in SAMPLES {
            for version in versions(sample) {
                let folder = samples().join(sample);
                let ended = run(&["report", &folder.to_string_lossy()], sample, &version);
                let kept = std::fs::read_to_string(folder.join(format!("report-{version}.txt"))).expect("the registry's report");
                match kept.strip_prefix("Refused: ") {
                    None => assert_eq!((text(&ended.stdout), ended.status.code()), (kept, Some(0)), "{sample}: {}", text(&ended.stderr)),
                    Some(why) => {
                        let said = (text(&ended.stdout), text(&ended.stderr), ended.status.code());
                        assert_eq!(said, (String::new(), format!("box: Blood refuses the package: {why}\n"), Some(1)), "{sample}");
                    }
                }
            }
        }
    }

    #[test]
    fn without_blood_it_says_so_and_ends_with_2() {
        let folder = samples().join("pages");
        let mut program = Command::new(env!("CARGO_BIN_EXE_box"));
        let ended = program.args(["verdicts", &folder.to_string_lossy()]).env("BOX_BLOOD", "/nowhere/blood").output().expect("to run box");
        assert_eq!(ended.status.code(), Some(2));
        assert!(text(&ended.stderr).starts_with("box: Blood gave no answer: Box can't run `/nowhere/blood`"), "{}", text(&ended.stderr));
        // The functions are listed all the same, each without a verdict.
        let listed: Value = serde_json::from_slice(&ended.stdout).expect("a report");
        assert_eq!(listed["functions"].as_array().map(Vec::len), Some(4));
        assert!(listed["functions"].as_array().unwrap().iter().all(|each| each["verdict"] == "unknown"));

        let ended = Command::new(env!("CARGO_BIN_EXE_box"))
            .args(["report", &folder.to_string_lossy()])
            .env("BOX_BLOOD", "/nowhere/blood")
            .output()
            .expect("to run box");
        assert_eq!((ended.status.code(), text(&ended.stdout)), (Some(2), String::new()));
    }

    #[test]
    fn a_folder_that_is_no_package_ends_with_2() {
        let ended = run(&["verdicts", &samples().to_string_lossy()], "pages", "0.0.24");
        assert_eq!((ended.status.code(), text(&ended.stdout)), (Some(2), String::new()));
        assert!(text(&ended.stderr).contains("has no package.blood"), "{}", text(&ended.stderr));
    }

    #[test]
    fn it_lists_the_functions_of_a_file() {
        let file = samples().join("forms/forms.blood");
        let ended = run(&["functions", &file.to_string_lossy()], "forms", "0.0.24");
        assert_eq!(ended.status.code(), Some(0), "{}", text(&ended.stderr));
        let listed: Value = serde_json::from_slice(&ended.stdout).expect("a list");
        let ids: Vec<&str> = listed["functions"].as_array().expect("functions").iter().map(|each| each["id"].as_str().unwrap()).collect();
        assert_eq!(ids, right("forms").0.iter().map(|each| each.0.as_str()).collect::<Vec<_>>());
    }

    /// A script in a new folder of its own, to stand for a Blood that doesn't end.
    fn script(name: &str, text: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let folder = std::env::temp_dir().join(format!("box-test-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder");
        let file = folder.join("blood");
        std::fs::write(&file, text).expect("a script");
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).expect("to make it run");
        file
    }

    fn is_running(process: &str) -> bool {
        Command::new("kill").args(["-0", process]).output().expect("to run kill").status.success()
    }

    /// Asks a script that gives no answer in time, and gives the number that the script wrote to `started`. On a busy
    /// computer the limit can pass before the script has run that far, and then there is nothing to look at. So the
    /// question is asked again with a longer limit, until the number is there. Each time Box has to say that it was late.
    fn late(executable: &Path, limits: [u64; 3]) -> String {
        use blood_box::blood::Program;
        let folder = executable.parent().expect("a folder");
        for limit in limits {
            let _ = std::fs::remove_file(folder.join("started"));
            let start = std::time::Instant::now();
            let said = Program { executable: executable.to_path_buf(), folder: folder.to_path_buf() }.ask(&["check", "--json"], limit);
            assert_eq!(said.err(), Some(Silent::Late(limit)));
            assert!(start.elapsed().as_secs() < 30, "it took {:?}", start.elapsed());
            let started = std::fs::read_to_string(folder.join("started")).unwrap_or_default();
            if !started.trim().is_empty() {
                return started.trim().to_owned();
            }
        }
        panic!("the script never wrote the number of what it started");
    }

    #[test]
    fn a_blood_that_takes_too_long_is_stopped_with_what_it_started() {
        let executable = script("late", "#!/bin/sh\nsleep 600 &\necho $! > started\nwait\n");
        let folder = executable.parent().expect("a folder").to_path_buf();
        let started = late(&executable, [1, 4, 16]);
        // The process may take a moment to be gone.
        let gone = (0..100).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(50));
            !is_running(&started)
        });
        assert!(gone, "what Blood started is still running");
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn a_blood_that_leaves_something_behind_doesn_t_hold_box_for_ever() {
        // The script ends at once, and what it started keeps the output open.
        let executable = script("left", "#!/bin/sh\nsleep 600 &\necho $! > started\necho '{\"ok\": true}'\n");
        let folder = executable.parent().expect("a folder").to_path_buf();
        let started = late(&executable, [2, 6, 18]);
        let _ = Command::new("kill").args(["-KILL", &started]).output();
        let _ = std::fs::remove_dir_all(folder);
    }
}
