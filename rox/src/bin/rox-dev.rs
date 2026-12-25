//! What Rox's own developers run.
//!
//!     rox-dev confirm             check every file in tests/files with real Rattle, and compare each verdict with tests/expected.json
//!     rox-dev confirm --accept    save what Rattle says now, and print what that changes, to be read before a commit
//!     rox-dev trial PATH..        run many crates or files at once, and summarize what Rox says
//!     rox-dev samples FOLDER      the same with Rattle's sample programs, copied to FOLDER as ordinary Rust
//!     rox-dev copies LIST FOLDER  run `rox roxify` for each NAME VERSION [FEATURE,..] in a file, and keep the copies and their reports in FOLDER. With `-` for the features, it has none. Without them, it has its default ones. It goes on where it stopped. With `--smaller`, a copy can lose more, and with `--build-scripts` Cargo runs the build scripts first, as `rox help` says.

//!     rox-dev pack                make the file that has Rattle in it, with the container of tools/lab.sh
//!
//! With `--fresh`, the first five prove everything again.

use rox::krate::{Crate, find};
use rox::rattle::{Crates, say};
use rox::report::Report;
use rox::rules::sha256;
use rox::{Unavailable, at, check, cli, memory, rattle, rounds, roxify};
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Instant;

type Done<T> = Result<T, Unavailable>;

fn stuck(why: impl std::fmt::Display) -> Unavailable {
    Unavailable(why.to_string())
}

fn main() -> std::process::ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let has = |switch: &str| words.iter().any(|w| w == switch);
    let paths: Vec<PathBuf> = words.iter().skip(1).filter(|w| !w.starts_with("--")).map(PathBuf::from).collect();
    let done = cli::stop_with_us().and_then(|()| match words.first().map(String::as_str) {
        Some("confirm") => confirm(has("--accept"), has("--fresh")),
        Some("trial") => trial(&paths, "crates", has("--fresh")),
        Some("samples") if paths.len() == 1 => trial(&samples(&paths[0])?, "programs", has("--fresh")),
        Some("copies") if paths.len() == 2 => {
            copies(&paths[0], &paths[1], has("--fresh"), roxify::May { smaller: has("--smaller"), scripts: has("--build-scripts") })
        }
        Some("causes") if paths.len() == 1 => {
            std::fs::read_to_string(&paths[0]).map(|results| print!("{}", rox::ledger::causes(&results))).map(|()| true).map_err(at(&paths[0]))
        }
        Some("pack") => pack(),
        _ => Err(stuck("say confirm, trial PATH.., samples FOLDER, copies LIST FOLDER, causes RESULTS or pack")),
    });
    match done {
        Ok(true) => 0.into(),
        Ok(false) => 1.into(),
        Err(why) => {
            say(&format!("rox-dev: {why}"));
            2.into()
        }
    }
}

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap_or(Path::new("."))
}

/// JSON with each level one space further in, as it is kept in the repository.
fn pretty(value: &impl Serialize) -> Done<String> {
    let mut made = vec![];
    value.serialize(&mut serde_json::Serializer::with_formatter(&mut made, serde_json::ser::PrettyFormatter::with_indent(b" "))).map_err(stuck)?;
    Ok(String::from_utf8(made).map_err(stuck)? + "\n")
}

/// The report of each crate, or what stopped its check. The checks share their builds. The second part of each says whether to ask what ends.
fn check_all(crates: Vec<(Crate, bool)>, fresh: bool) -> Done<Vec<Done<Report>>> {
    rattle::start()?;
    let start = Instant::now();
    let build = |crates: &Crates| {
        say(&format!("{:.0}s: proving {} copies", start.elapsed().as_secs_f64(), crates.len()));
        if fresh { rattle::build(crates) } else { memory::build(crates) }
    };
    let job = |(each, ends): (Crate, bool)| move |ask: &rattle::Build| check::check(Arc::new(each), ask, ends, false);
    Ok(rounds::run(crates.into_iter().map(job).collect(), &build))
}

/// The files and packages below a folder. What is in a package is not listed.
fn cases(folder: &Path, found: &mut Vec<PathBuf>) -> Done<()> {
    if folder.join("Cargo.toml").exists() {
        found.push(folder.join("Cargo.toml"));
        return Ok(());
    }
    for entry in std::fs::read_dir(folder).map_err(at(folder))? {
        let path = entry.map_err(at(folder))?.path();
        if path.is_dir() {
            cases(&path, found)?;
        } else if path.extension().is_some_and(|e| e == "rs") {
            found.push(path);
        }
    }
    found.sort();
    Ok(())
}

fn said(report: &Report) -> Vec<String> {
    let mut lines = vec![];
    for v in &report.functions {
        let ends = if v.ends == "not asked" { String::new() } else { format!(", ends {}", v.ends) };
        lines.push(format!("{} {}: safe {}, panics {}{ends}", v.file, v.name, v.safe, v.panics));
        lines.extend(v.rules.iter().map(|r| format!("  rule {} {}: {}", r.line, r.proved, r.text)));
        lines.extend(v.reasons.iter().map(|r| format!("  line {}: {}", r.line, r.message)));
    }
    lines.extend(report.aside.iter().map(|a| format!("set aside: {} {}", a.file, a.id)));
    lines.extend(report.refused.iter().map(|p| format!("stopped at {} {}: {}", p.file, p.line, p.message)));
    lines.extend(report.notes.iter().cloned());
    lines.iter().flat_map(|line| line.split('\n').map(str::to_string)).collect()
}

/// The lines that only one of two texts has, in order, those of the first with `-`.
fn changes(old: &[String], new: &[String]) -> Vec<String> {
    let mut same = vec![vec![0; new.len() + 1]; old.len() + 1];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            same[i][j] = if old[i] == new[j] { same[i + 1][j + 1] + 1 } else { same[i + 1][j].max(same[i][j + 1]) };
        }
    }
    let (mut i, mut j, mut found) = (0, 0, vec![]);
    while i < old.len() || j < new.len() {
        if i < old.len() && j < new.len() && old[i] == new[j] {
            (i, j) = (i + 1, j + 1);
        } else if j == new.len() || i < old.len() && same[i + 1][j] >= same[i][j + 1] {
            found.push(format!("-{}", old[i]));
            i += 1;
        } else {
            found.push(format!("+{}", new[j]));
            j += 1;
        }
    }
    found
}

fn confirm(accept: bool, fresh: bool) -> Done<bool> {
    let (start, folder, saved) = (Instant::now(), root().join("tests/files"), root().join("tests/expected.json"));
    let mut paths = vec![];
    cases(&folder, &mut paths)?;
    let crates = paths.iter().map(|p| Ok((find(p, &Default::default())?, p.file_stem().is_some_and(|s| s == "ends")))).collect::<Done<Vec<_>>>()?;
    let mut found = BTreeMap::new();
    for (path, report) in paths.iter().zip(check_all(crates, fresh)?) {
        found.insert(rox::krate::relative(path, &folder), said(&report?));
    }
    let expected: BTreeMap<String, Vec<String>> = match std::fs::read(&saved) {
        Ok(text) => serde_json::from_slice(&text).map_err(stuck)?,
        Err(_) => BTreeMap::new(),
    };
    let mut differ = vec![];
    for name in expected.keys().chain(found.keys()).collect::<BTreeSet<_>>() {
        let (old, new) = (expected.get(name).cloned().unwrap_or_default(), found.get(name).cloned().unwrap_or_default());
        differ.extend(changes(&old, &new).iter().map(|line| format!("{} {name}: {}", &line[..1], &line[1..])));
    }
    if accept {
        std::fs::write(&saved, pretty(&found)?).map_err(at(&saved))?;
    }
    println!("{}", if differ.is_empty() { format!("All {} files are as expected.", paths.len()) } else { differ.join("\n") });
    println!("{:.0} seconds.", start.elapsed().as_secs_f64());
    Ok(differ.is_empty() || accept)
}

fn samples(copies: &Path) -> Done<Vec<PathBuf>> {
    let from = root().join("../rattle/rattle/tests/first_programs");
    std::fs::create_dir_all(copies).map_err(at(copies))?;
    let mut paths = vec![];
    for entry in std::fs::read_dir(&from).map_err(at(&from))? {
        let folder = entry.map_err(at(&from))?.path();
        if let Ok(text) = std::fs::read_to_string(folder.join("src/main.rt")) {
            let copy = copies.join(format!("{}.rs", folder.file_name().unwrap_or_default().to_string_lossy()));
            std::fs::write(&copy, text.replacen("#![dialect(Rust)]\n", "\n", 1)).map_err(at(&copy))?;
            paths.push(copy);
        }
    }
    paths.sort();
    Ok(paths)
}

fn trial(paths: &[PathBuf], kind: &str, fresh: bool) -> Done<bool> {
    let (start, out) = (Instant::now(), root().join("results").join(kind));
    std::fs::create_dir_all(&out).map_err(at(&out))?;
    let (mut names, mut crates) = (vec![], vec![]);
    for path in paths {
        let is_file = path.extension().is_some_and(|e| e == "rs");
        let name = if is_file { path.file_stem() } else { path.file_name() }.unwrap_or_default().to_string_lossy().into_owned();
        match find(path, &Default::default()) {
            Ok(found) => {
                crates.push((found, false));
                names.push(name);
            }
            Err(why) => println!("{name}: {why}"),
        }
    }
    let told = |counts: &[(&str, usize)]| counts.iter().map(|(what, n)| format!("{n} {what}")).collect::<Vec<_>>().join(", ");
    let mut totals: Vec<(&str, usize)> = vec![];
    for (name, report) in names.iter().zip(check_all(crates, fresh)?) {
        let mut report = match report {
            Ok(report) => report,
            Err(why) => {
                println!("{name}: {why}");
                continue;
            }
        };
        report.folder = name.clone(); // the same on every machine
        let place = out.join(format!("{name}.json"));
        std::fs::write(&place, pretty(&report)?).map_err(at(&place))?;
        let safe = |is: &str| report.functions.iter().filter(|v| v.safe == is).count();
        let panics = |is: &str| report.functions.iter().filter(|v| v.panics == is).count();
        let counts = [
            ("functions", report.functions.len()),
            ("safe", safe("yes")),
            ("safe if", safe("yes, if")),
            ("never", panics("never")),
            ("may", panics("may")),
            ("unknown", panics("unknown")),
            ("builds", report.builds),
        ];
        totals = counts.iter().enumerate().map(|(i, (what, n))| (*what, n + totals.get(i).map_or(0, |t| t.1))).collect();
        let stops: Vec<String> = report.refused.iter().take(3).map(|p| format!("{}:{} {}", p.file, p.line, p.message)).collect();
        println!("{name}: {} {:?} {stops:?}", told(&counts), report.notes);
    }
    println!("all: {}. {:.0} seconds.", told(&totals), start.elapsed().as_secs_f64());
    Ok(true)
}

const TOGETHER: usize = 8; // crates that share builds

/// A project that uses one crate, with its default features or with just those given. Cargo downloads what it needs.
fn project_with(name: &str, version: &str, features: Option<&str>, folder: &Path) -> Done<PathBuf> {
    let project = folder.join("projects").join(format!("{name}-{version}"));
    if !project.join("Cargo.lock").exists() {
        std::fs::create_dir_all(project.join("src")).map_err(at(&project))?;
        let plain = version.split('+').next().unwrap_or(version);
        let mut about =
            format!("[package]\nname = \"uses-one\"\nversion = \"0.0.0\"\nedition = \"2024\"\n[workspace]\n[dependencies.{name}]\nversion = \"={plain}\"\n");
        if let Some(features) = features {
            let features: Vec<&str> = features.split(',').filter(|f| !["", "-"].contains(f)).collect();
            about += &format!("default-features = false\nfeatures = {features:?}\n");
        }
        std::fs::write(project.join("Cargo.toml"), about).map_err(at(&project))?;
        std::fs::write(project.join("src/lib.rs"), "").map_err(at(&project))?;
        output(Command::new("cargo").args(["fetch", "--quiet"]).current_dir(&project), &[])?;
    }
    Ok(project)
}

/// Copy many crates, and keep a line of JSON about each in results.jsonl. A crate that is in there isn't tried again.
fn copies(list: &Path, folder: &Path, fresh: bool, may: roxify::May) -> Done<bool> {
    rattle::start()?;
    std::fs::create_dir_all(folder.join("reports")).map_err(at(folder))?;
    let place = folder.join("results.jsonl");
    let done: Vec<Value> = std::fs::read_to_string(&place).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    let words = std::fs::read_to_string(list).map_err(at(list))?;
    let all = words.lines().filter_map(|l| {
        let mut parts = l.split_whitespace();
        Some((parts.next()?, parts.next()?, parts.next()))
    });
    let left: Vec<(&str, &str, Option<&str>)> = all.filter(|(n, v, _)| !done.iter().any(|d| d["name"] == *n && d["version"] == *v)).collect();
    let build = |crates: &Crates| if fresh { rattle::build(crates) } else { memory::build(crates) };
    let one = |name: &str, version: &str, features: Option<&str>, ask: &rattle::Build| -> Done<Value> {
        let project = project_with(name, version, features, folder)?;
        let made = roxify::roxify(name, &project, ask, may)?;
        let kept = format!("reports/{name}-{version}.json");
        std::fs::write(folder.join(&kept), pretty(&made.now)?).map_err(at(folder))?;
        let counts = |report: &Report| {
            let count = |is: &dyn Fn(&rox::report::Verdict) -> bool| report.functions.iter().filter(|v| is(v)).count();
            json!({
                "functions": report.functions.len(), "safe": count(&|v| v.safe == "yes"), "safe_if": count(&|v| v.safe == "yes, if"),
                "never": count(&|v| v.panics == "never"), "may": count(&|v| v.panics == "may"),
            })
        };
        let stop = made.now.refused.first().map(|p| format!("{}:{} {}", p.file, p.line, p.message));
        Ok(json!({"before": counts(&made.before), "now": counts(&made.now), "changed": made.changes.len(), "stop": stop, "copy": made.folder, "report": kept}))
    };
    let start = Instant::now();
    for group in left.chunks(TOGETHER) {
        let jobs = group.iter().map(|(name, version, features)| {
            let one = &one;
            move |ask: &rattle::Build| one(name, version, *features, ask)
        });
        let mut answers = rounds::run(jobs.collect(), &build);
        for ((name, version, features), answer) in group.iter().zip(&mut answers) {
            // A crate that takes too long stops those that shared its build, so each of them gets a try of its own.
            if answer.as_ref().is_err_and(|why| why.0.contains("didn't finish") || why.0.contains("The prover stopped")) {
                *answer = one(name, version, *features, &build);
            }
            let mut line = match answer {
                Ok(line) => line.clone(),
                Err(why) => json!({"error": why.0}),
            };
            (line["name"], line["version"], line["features"]) = (json!(name), json!(version), json!(features));
            let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&place).map_err(at(&place))?;
            writeln!(file, "{line}").map_err(at(&place))?;
        }
        say(&format!("{:.0}s: {}", start.elapsed().as_secs_f64(), group.iter().map(|(n, ..)| *n).collect::<Vec<_>>().join(", ")));
    }
    Ok(true)
}

const LAB: &str = "rox-lab";
const SAMPLE: &str = "packed";
const STEPS: [&str; 4] = ["interface", "contracts", "theorem", "typing"];

/// What a program prints, once it has read `input`. Its errors go to the terminal.
fn output(command: &mut Command, input: &[u8]) -> Done<Vec<u8>> {
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().map_err(stuck)?;
    let (to, mut from, mut found) = (child.stdin.take(), child.stdout.take(), vec![]);
    std::thread::scope(|scope| {
        scope.spawn(move || to.map(|mut to| to.write_all(input)));
        from.as_mut().map(|from| from.read_to_end(&mut found))
    })
    .transpose()
    .map_err(stuck)?;
    if child.wait().map_err(stuck)?.success() { Ok(found) } else { Err(stuck(format!("{command:?} failed"))) }
}

fn lab(command: &str, input: &[u8]) -> Done<Vec<u8>> {
    output(Command::new("docker").args(["exec", "-i", "-w", "/src/rox", LAB, "sh", "-c", command]), input)
}

fn docker(words: &[&str]) -> Done<Vec<u8>> {
    output(Command::new("docker").args(words), &[])
}

fn list(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

/// What Bazel says about how it proves a crate.
struct Actions {
    data: Value,
}

impl Actions {
    fn by_id(&self, kind: &str, id: &Value) -> &Value {
        list(&self.data[kind]).find(|each| each["id"] == *id).unwrap_or(&Value::Null)
    }

    fn path(&self, id: &Value) -> String {
        let fragment = self.by_id("pathFragments", id);
        let parent = if fragment["parentId"].is_null() { String::new() } else { self.path(&fragment["parentId"]) + "/" };
        parent + text(&fragment["label"])
    }

    fn members(&self, id: &Value, seen: &mut BTreeSet<String>, found: &mut BTreeSet<String>) {
        if seen.insert(id.to_string()) {
            let set = self.by_id("depSetOfFiles", id);
            found.extend(list(&set["directArtifactIds"]).map(|a| self.path(&self.by_id("artifacts", a)["pathFragmentId"])));
            list(&set["transitiveDepSetIds"]).for_each(|below| self.members(below, seen, found));
        }
    }

    /// The step that proves a part, which Bazel calls `RattleTheorem` and so on.
    fn step(&self, name: &str) -> Done<&Value> {
        let called = |a: &&Value| text(&a["mnemonic"]).strip_prefix("Rattle").is_some_and(|n| n.to_lowercase() == name);
        list(&self.data["actions"]).filter(called).last().ok_or_else(|| stuck("Rattle proves a crate in other steps now, so read bazel/proofs.bzl again."))
    }
}

/// Pack what Rattle needs to prove a crate, and nothing else, into one file that Docker can import.
///
/// It writes _build/rox-rattle-ID.tar.zst, and _build/prover.json beside it, which says which file that is. grotto has a copy, in `prover/`, for all
/// that use the prover, so put it there by pull request, and then name that commit in rox/Cargo.toml. The file has
/// the compiler, which is one static program, the compiled standard library, the checked logic with its sources,
/// the licenses, and Alpine's shell. Its ID is a hash of all of that, so the same files give the same ID.
/// The system below Rattle, of which we take a shell with its tools, and the library that it needs. tools/licenses has their terms.
const BASE: &str = "alpine@sha256:294b683cb724975bec92580e1e685676bd4b50bda910ddb8c51d4cabeaec77e6";
/// Where people get the file, in parts that GitHub takes.
const SITE: &str = "https://querygraph.github.io/rox/";
const PART: usize = 90_000_000;

/// Whether we take this from the base. Each of a shell's tools is a link to busybox.
fn is_needed(path: &str, link: &str) -> bool {
    link == "/bin/busybox"
        || ["bin", "sbin", "usr", "usr/bin", "usr/sbin", "lib", "tmp", "bin/busybox"].contains(&path)
        || path.starts_with("lib/ld-musl")
        || path.starts_with("lib/libc.musl")
}

fn pack() -> Done<bool> {
    let build = format!(
        "load(\"@rattle//bazel:rules.bzl\", \"rattle_library\")\nrattle_library(name = \"{SAMPLE}\", const_eval = True, root = \"src/lib.rs\", srcs = [\"src/lib.rs\"], proofs = [], deps = [\"@rattle//library/std\"])\n"
    );
    let sample = format!("mkdir -p gen/{SAMPLE}/src && cat > gen/{SAMPLE}/BUILD.bazel && echo \"pub fn a() {{}}\" > gen/{SAMPLE}/src/lib.rs");
    lab(&sample, build.as_bytes())?;
    lab(&format!("bazel --max_idle_secs=86400 build --jobs=8 --curses=no --noshow_progress //gen/{SAMPLE}"), &[])?;
    let data = lab(&format!("bazel aquery //gen/{SAMPLE} --output=jsonproto 2>/dev/null"), &[])?;
    let actions = Actions { data: serde_json::from_slice(&data).map_err(stuck)? };
    let (mut inputs, mut words) = (BTreeSet::new(), Map::new());
    for name in STEPS {
        let step = actions.step(name)?;
        let mut seen = BTreeSet::new();
        list(&step["inputDepSetIds"]).for_each(|id| actions.members(id, &mut seen, &mut inputs));
        // The words of each step that are the same for every crate. src/rattle.rs adds a crate's own.
        words.insert(name.to_string(), step["arguments"].clone());
    }
    inputs.retain(|name| !name.contains(&format!("gen/{SAMPLE}/")));
    let typing = actions.step("typing")?;
    let environment: Map<String, Value> = list(&typing["environmentVariables"]).map(|e| (text(&e["key"]).to_string(), e["value"].clone())).collect();

    let commit = output(Command::new("git").args(["--no-optional-locks", "-C"]).arg(root().join("../rattle")).args(["rev-parse", "HEAD"]), &[])?;
    let tar = "tar -chf - --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner";
    let names = inputs.iter().cloned().collect::<Vec<_>>().join("\n");
    let files = lab(&format!("cd \"$(bazel info execution_root 2>/dev/null)\" && {tar} -T -"), names.as_bytes())?;
    let notices = lab(&format!("cd /src/rattle && {tar} LICENSE NOTICE rattle/NOTICE antt/NOTICE.md"), &[])?;
    let made = docker(&["create", "--platform", "linux/amd64", BASE])?;
    let alpine = String::from_utf8_lossy(&made).trim().to_string();
    let base = docker(&["export", &alpine]);
    let mut terms = tar::Builder::new(vec![]);
    terms.append_dir_all("base", root().join("tools/licenses")).map_err(stuck)?;
    let terms = terms.into_inner().map_err(stuck)?;
    docker(&["rm", &alpine])?;

    let (mut about, mut packed) = (Vec::new(), tar::Builder::new(vec![]));
    for (prefix, archive) in [("", base?), ("rattle/", files), ("licenses/", notices), ("licenses/", terms)] {
        for entry in tar::Archive::new(archive.as_slice()).entries().map_err(stuck)? {
            let mut entry = entry.map_err(stuck)?;
            let path = entry.path().map_err(stuck)?.to_string_lossy().trim_end_matches('/').to_string();
            let (mut header, path, mut content) = (entry.header().clone(), format!("{prefix}{path}"), vec![]);
            let kind = header.entry_type();
            let link = entry.link_name().map_err(stuck)?.map(|l| l.to_string_lossy().into_owned()).unwrap_or_default();
            if prefix.is_empty() && !is_needed(&path, &link) {
                continue;
            }
            let link = if kind.is_hard_link() { format!("{prefix}{link}") } else { link };
            entry.read_to_end(&mut content).map_err(stuck)?;
            header.set_mtime(0);
            header.set_uid(0);
            header.set_gid(0);
            about.extend(format!("{path} {} {link} {}\n", header.mode().map_err(stuck)?, sha256(&content)).into_bytes());
            if link.is_empty() {
                packed.append_data(&mut header, &path, content.as_slice()).map_err(stuck)?;
            } else {
                packed.append_link(&mut header, &path, &link).map_err(stuck)?;
            }
        }
    }
    let id = &sha256(&about)[..16];
    let place = root().join(format!("_build/rox-rattle-{id}.tar.zst"));
    std::fs::create_dir_all(root().join("_build")).map_err(stuck)?;
    let small = output(Command::new("zstd").args(["-19", "-T0", "-q", "-c"]), &packed.into_inner().map_err(stuck)?)?;
    std::fs::write(&place, &small).map_err(at(&place))?;
    let name = place.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let mut parts = vec![];
    for (i, part) in small.chunks(PART).enumerate() {
        parts.push(format!("{name}.{}", i + 1));
        let place = root().join("_build").join(&parts[i]);
        std::fs::write(&place, part).map_err(at(&place))?;
    }
    let described = json!({
        "id": id, "file": name, "site": SITE, "parts": parts, "sha256": sha256(&small), "bytes": small.len(),
        "rattle": String::from_utf8_lossy(&commit).trim(), "program": words["typing"][0], "environment": environment, "steps": words, "sample": SAMPLE,
    });
    let prover = root().join("_build/prover.json");
    std::fs::write(&prover, pretty(&described)?).map_err(at(&prover))?;
    println!("{} has {} of Rattle's files, and is {} MB.", place.display(), inputs.len(), small.len() >> 20);
    Ok(true)
}
