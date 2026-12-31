//! `rox check PATH`, `rox verdicts PATH` and `rox functions PATH`.

use crate::krate::{self, Visible, relative, resolve};
use crate::report::{Report, Verdict};
use crate::source::{get, string};
use crate::{Unavailable, approvals, check, examples, file, memory, rattle, roxify, setup, verdicts};
use serde_json::json;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

const HELP: &str = "Check Rust with Rattle and AnTT, review reports and replay project proofs through Rat.

rox --version        print the installed Rox version
rox setup            download Rattle, once, and have Docker unpack it
rox check PROJECT    check the claims in rox.toml through Rat, allowing reuse
rox prove PROJECT    request fresh proofs through Rat
rox replay PROJECT   replay the saved evidence through Rat
rox coverage PROJECT check and count selected claims separately from all declared claims
rox list-claims PROJECT list the declared claims without starting Rat
rox claims REQUEST.json --out DIR   answer a Rust engine request from Rat
rox check PATH       say which functions are safe, and which can panic
rox verdicts PATH    say the same for other programs, as `verdicts-1`: a verdict for each function, what was asked of it, and why
rox compare BASE NOW compare two reports of the same format and tool, and print rox-compare-1 JSON.
                     Exit 0 if the proved claims were kept, 1 on loss, 2 for invalid inputs. This runs no prover.
rox functions PATH   list the functions of a file, for an editor
rox work REPORT      review verdicts-1, Rox, Box, Box AnTT or Lox JSON as a rox-work-1 list. Use - to read standard input
rox status REPLAY INFO [--since UNIX_SECONDS]
                     compare rat-replay-1 and rat-info-1. Exit 0 only for a matching successful recheck
rox roxify NAME      copy a crate that your project uses into its folder `roxified`, changed so that Rattle can check more of it.
                     It builds the copy with Cargo, which runs build scripts

PATH is an .rs file, or a folder with a src/lib.rs or src/main.rs.
PROJECT is a folder with rox.toml. Use --claim NAME repeatedly for a subset
or --file PATH for one project-relative source, specification or proof. Use
--overlay DIR for unsaved files, --out DIR for evidence outside the project, and
--json for a rox-claims-1 report. ROX_RAT selects the Rat executable.
--approved FILE compares exported project statements. --require-reviewed FILE
also requires a decision for every requested claim. Review never changes a
proof verdict. A review failure makes the command fail even if Rat returned 0.
Project exits are 0 for all proved, 1 for open or refuted, 2 for unknown or stale.
`rox verdicts` takes the options of `rox check` other than `--json`, `--approved` and `--require-reviewed`.
If Rox refuses any input, inspect `refused` in `rox check --json`. No portable verdicts can cover that run.
`rox roxify NAME PATH` takes another project than the one in this folder. NAME can have a version, as in `slab@0.4.12`.
`rox roxify --repo FROM TO` copies a whole Git repository, for crates that aren't published: what Git follows in FROM goes to a new
folder TO, and each crate of its workspace is changed there, where it lies. TO builds as it is, and ROXIFIED.md in it says what came of each crate.

Options of `rox check`:
  --ends            also say which functions always end, which takes longer
  --examples        also run the functions that may panic, on small, extreme and random values, to find an input that shows it
  --crate NAME      check a crate that the project at PATH uses, as that project uses it. NAME can have a version
  --approved FILE   also fail if a rule isn't the one that was approved, going by a file that the editor exported
  --require-reviewed FILE
                    instead, require an exact review of every caller-facing rule in the crate, with at least one such rule.
                    An .rs path limits which functions must be proved, but review still covers the entire crate
  --json            print a report for other tools
  --progress        print a JSON line on standard error before each build

Option of `rox roxify`:
  --smaller         also take out what a check can do without, if more functions then get an answer than are lost

Options of more than one:
  --build-scripts   `check`, `functions` and `roxify`: first have Cargo run the build scripts, and use the code that they choose. This
                    runs code of all crates that the project uses, as any build does
  --fresh           `check` and `roxify`: prove everything again, even what Rox remembers
  --visible         `check` and `functions`: read a JSON object from standard input, with the text of files by full path, and use it in
                    place of what is saved
  --listed          `check`, with `--visible` and `--json`: that object names every file of the crate and of what is beside it. If it
                    doesn't, stop before any proof, with a report that has no verdict. For an editor, which shows a verdict only while
                    the files that it listed stay as they are
  --minutes N       `check` and `roxify`: let Rattle take N minutes for one step, and not 5. For a crate with very many impls, which can
                    also take 30 GB of memory
  --budget N        `check` and `roxify`: after N minutes, ask about no more of the crates that the project uses, and report on what there
                    is. Those that are left count as crates without a verdict. Rox remembers the answers, so the next check goes further

Exit status for checks: 0 if every selected function is proved safe, never panics beyond its rule and keeps its rules,
and any required review passes. 1 for an unmet requirement, code Rattle or Rox can't read, or a file without functions
in a crate that has some. 2 if the check couldn't run.
";

#[derive(Default)]
struct Options {
    project: crate::claims::Options,
    command: String,
    /// The crate to copy, or to check in place of the project.
    name: String,
    path: Option<PathBuf>,
    baseline: Option<PathBuf>,
    since: u64,
    approved: Option<PathBuf>,
    require_reviewed: Option<PathBuf>,
    minutes: Option<u32>,
    budget: Option<u32>,
    switches: Vec<String>,
}

impl Options {
    fn read(words: impl Iterator<Item = String>) -> Result<Options, String> {
        let (mut options, mut words) = (Options::default(), words);
        options.command = words.next().unwrap_or_default();
        let allowed: &[&str] = match options.command.as_str() {
            "check" => &["--build-scripts", "--ends", "--examples", "--fresh", "--json", "--listed", "--progress", "--visible"],
            "prove" | "replay" | "coverage" | "list-claims" => &["--json"],
            "verdicts" => &["--build-scripts", "--ends", "--examples", "--fresh", "--progress", "--visible"],
            "functions" => &["--build-scripts", "--visible"],
            "compare" | "work" | "status" => &[],
            "setup" => &[],
            "roxify" => &["--build-scripts", "--fresh", "--repo", "--smaller"],
            "" => {
                return Err(
                    "Say `setup`, `check`, `prove`, `replay`, `coverage`, `verdicts`, `compare`, `work`, `status`, `functions` or `roxify`.".to_string()
                );
            }
            other => return Err(format!("Rox has no command `{other}`.")),
        };
        let checks = ["check", "verdicts"].contains(&options.command.as_str());
        let reviews = matches!(options.command.as_str(), "check" | "prove" | "replay" | "coverage");
        while let Some(word) = words.next() {
            if allowed.contains(&word.as_str()) {
                options.switches.push(word);
            } else if matches!(options.command.as_str(), "check" | "prove" | "replay" | "coverage" | "list-claims")
                && matches!(word.as_str(), "--claim" | "--file" | "--out" | "--overlay")
            {
                let value = words.next().filter(|s| !s.is_empty() && !s.starts_with('-')).ok_or_else(|| format!("{word} needs a value."))?;
                match word.as_str() {
                    "--claim" => options.project.names.push(value),
                    "--file" if options.project.file.is_none() => options.project.file = Some(value),
                    "--out" if options.project.out.is_none() => options.project.out = Some(value.into()),
                    "--overlay" if options.project.overlay.is_none() => options.project.overlay = Some(value.into()),
                    _ => return Err(format!("Specify {word} only once.")),
                }
            } else if reviews && matches!(word.split('=').next(), Some("--approved" | "--require-reviewed")) {
                let (flag, file) = match word.split_once('=') {
                    Some((flag, path)) => (flag, Some(path.to_string())),
                    None => (word.as_str(), words.next().filter(|s| !s.starts_with('-'))),
                };
                let dest = if flag == "--approved" { &mut options.approved } else { &mut options.require_reviewed };
                if dest.is_some() {
                    return Err(format!("Give `{flag}` just one file."));
                }
                *dest = Some(file.filter(|s| !s.is_empty()).ok_or_else(|| format!("`{flag}` needs a file."))?.into());
            } else if word == "--crate" && checks {
                options.name = words.next().filter(|name| !name.is_empty()).ok_or("`--crate` needs a name.")?;
            } else if word == "--minutes" && (checks || options.command == "roxify") {
                let minutes = words.next().and_then(|n| n.parse().ok()).filter(|n| (1..=600).contains(n));
                options.minutes = Some(minutes.ok_or("`--minutes` needs a number from 1 to 600.")?);
            } else if word == "--budget" && (checks || options.command == "roxify") {
                let minutes = words.next().and_then(|n| n.parse().ok()).filter(|n| (1..=6000).contains(n));
                options.budget = Some(minutes.ok_or("`--budget` needs a number of minutes from 1 to 6000.")?);
            } else if options.command == "status" && word == "--since" {
                options.since = words.next().and_then(|v| v.parse().ok()).ok_or("Expected Unix seconds after --since.")?;
            } else if (word.starts_with('-') && !(word == "-" && options.command == "work")) || options.path.is_some() || options.command == "setup" {
                return Err(format!("Rox doesn't expect `{word}` there."));
            } else if matches!(options.command.as_str(), "compare" | "status") && options.baseline.is_none() {
                options.baseline = Some(word.into());
            } else if options.command == "roxify" && options.name.is_empty() {
                options.name = word;
            } else {
                options.path = Some(word.into());
            }
        }
        match options.command.as_str() {
            "compare" if options.path.is_none() => Err("Say `rox compare BASE NOW` with two verdicts-1 files.".to_string()),
            "status" if options.path.is_none() => Err("Say `rox status REPLAY INFO`.".into()),
            "work" if options.path.is_none() => Err("Say `rox work REPORT`.".into()),
            "roxify" if options.has("--repo") && options.path.is_none() => Err("Say which repository to copy, and where to.".to_string()),
            "roxify" if options.name.is_empty() => Err("Say which crate.".to_string()),
            "check" | "verdicts" | "functions" | "prove" | "replay" | "coverage" | "list-claims" if options.path.is_none() => {
                Err("Say which file or folder.".to_string())
            }
            _ if options.approved.is_some() && options.require_reviewed.is_some() => Err("Choose either `--approved` or `--require-reviewed`.".to_string()),
            "check" if options.has("--listed") && !(options.has("--visible") && options.has("--json")) => {
                Err("`--listed` goes with `--visible` and `--json`.".to_string())
            }
            _ => Ok(options),
        }
    }

    fn has(&self, switch: &str) -> bool {
        self.switches.iter().any(|s| s == switch)
    }
}

fn say(line: impl std::fmt::Display) {
    // A reader such as `head` may have stopped listening.
    let _ = writeln!(std::io::stdout(), "{line}");
}

/// Runs the command line, and gives the exit status.
pub fn main() -> u8 {
    let words: Vec<String> = std::env::args_os().skip(1).map(|w| w.to_string_lossy().into_owned()).collect();
    if words == ["--version"] {
        say(concat!("rox ", env!("CARGO_PKG_VERSION")));
        return 0;
    }
    if words.iter().any(|w| w == "--help" || w == "-h") {
        say(HELP.trim_end());
        return 0;
    }
    if words.first().is_some_and(|w| w == "claims") {
        return match crate::claims::engine::run(&words[1..]) {
            Ok((exit, run)) => {
                say(run);
                exit
            }
            Err(why) => {
                rattle::say(&format!("rox claims: {why}"));
                2
            }
        };
    }
    let options = match Options::read(words.into_iter()) {
        Ok(options) => options,
        Err(why) => {
            rattle::say(&format!("rox: {why} `rox --help` lists what it takes."));
            return 2;
        }
    };
    match run(&options) {
        Ok(status) => status,
        Err(Unavailable(why)) => {
            rattle::say(&format!("rox: {why}"));
            2
        }
    }
}

/// When we are asked to stop, stop what we started too.
pub fn stop_with_us() -> Result<(), Unavailable> {
    use signal_hook::consts::{SIGINT, SIGTERM};
    let mut signals = signal_hook::iterator::Signals::new([SIGINT, SIGTERM]).map_err(|e| Unavailable(e.to_string()))?;
    std::thread::spawn(move || {
        if let Some(signal) = signals.forever().next() {
            rattle::stop();
            examples::stop();
            std::process::exit(128 + signal);
        }
    });
    Ok(())
}

/// Use the identical Rattle invocation and build metadata for Rust and project checks.
fn verify(of: &Arc<krate::Crate>, options: &Options, selected_file: Option<String>) -> Result<(Report, Option<String>), Unavailable> {
    stop_with_us()?;
    rattle::start()?;
    let round = AtomicUsize::new(0);
    let hits = AtomicUsize::new(0);
    let batches = AtomicUsize::new(0);
    let past = (!options.has("--fresh")).then(rattle::cache);
    let version = memory::version();
    let prove = |crates: &rattle::Crates| {
        batches.fetch_add(1, Relaxed);
        rattle::build(crates)
    };
    let build = |crates: &rattle::Crates| {
        if options.has("--progress") {
            rattle::say(&json!({"round": round.fetch_add(1, Relaxed) + 1}).to_string());
        }
        match &past {
            Some(folder) => memory::counted(crates, &prove, folder, &version, &hits),
            None => prove(crates),
        }
    };
    let checked = check::check_again(of.clone(), &build, options.has("--ends"), options.has("--examples"), past.as_deref());
    // If Rattle takes too long, there is no answer. `rox verdicts` then still lists each function, with that as the reason.
    let late = checked.as_ref().err().filter(|why| options.command == "verdicts" && why.0 == rattle::late()).map(|why| why.0.clone());
    let mut report = match &late {
        Some(why) => check::unanswered(of.clone(), why),
        None => checked?,
    };
    report.verification = Some(crate::report::Verification {
        rattle: grotto_prover::rattle(),
        prover_sha256: grotto_prover::told("sha256"),
        fresh: past.is_none(),
        cache_hits: hits.load(Relaxed),
        prover_batches: batches.load(Relaxed),
        ends: options.has("--ends"),
        examples: options.has("--examples"),
        build_scripts: options.has("--build-scripts"),
        selected_file,
    });
    Ok((report, late))
}

pub(crate) fn fresh_for_claims(of: &Arc<krate::Crate>) -> Result<Report, Unavailable> {
    let options = Options { command: "check".into(), switches: vec!["--fresh".into()], ..Options::default() };
    Ok(verify(of, &options, None)?.0)
}

fn run(options: &Options) -> Result<u8, Unavailable> {
    if let Some(path) = &options.path
        && (matches!(options.command.as_str(), "prove" | "replay" | "coverage" | "list-claims")
            || options.project.given()
            || options.command == "check" && path.is_dir() && path.join("rox.toml").symlink_metadata().is_ok())
    {
        if !options.name.is_empty()
            || options.budget.is_some()
            || options.minutes.is_some()
            || options.switches.iter().any(|s| !matches!(s.as_str(), "--json" | "--fresh"))
        {
            return Err(Unavailable("Rust-specific flags cannot be applied to a rox.toml project.".into()));
        }
        let operation = match options.command.as_str() {
            "check" if options.has("--fresh") => "prove",
            "coverage" => "check",
            word => word,
        };
        let approvals = options.require_reviewed.as_deref().map(|path| (path, true)).or_else(|| options.approved.as_deref().map(|path| (path, false)));
        match crate::claims::run(path, operation, &options.project, approvals) {
            Ok((exit, report)) => {
                if options.has("--json") || operation == "list-claims" {
                    say(report);
                } else {
                    say(crate::claims::describe(&report));
                }
                return Ok(exit);
            }
            Err(why) => {
                if options.has("--json") {
                    say(json!({"format":"rox-claims-error-1","operation":operation,"exit":2,"message":why}));
                }
                return Err(Unavailable(why));
            }
        }
    }
    if options.command == "work" {
        let path = options.path.as_ref().unwrap();
        let data = if path.as_os_str() == "-" { std::io::read_to_string(std::io::stdin()) } else { std::fs::read_to_string(path) }.map_err(crate::at(path))?;
        say(crate::work::work(&data).map_err(Unavailable)?);
        return Ok(0);
    }
    if let (Some(base), Some(now)) = (&options.baseline, &options.path) {
        let read = |path: &PathBuf| std::fs::read_to_string(path).map_err(crate::at(path));
        if options.command == "status" {
            let parse = |path: &PathBuf| serde_json::from_str(&read(path)?).map_err(|e| Unavailable(e.to_string()));
            let result = crate::status::status(&parse(base)?, &parse(now)?, options.since).map_err(Unavailable)?;
            let passed = result["status"] == "proved";
            say(result);
            return Ok(u8::from(!passed));
        }
        let compared = crate::compare::compare(&read(base)?, &read(now)?).map_err(Unavailable)?;
        say(serde_json::to_string_pretty(&compared).map_err(|e| Unavailable(e.to_string()))?);
        return Ok(compared.exit());
    }
    let start = Instant::now();
    options.minutes.into_iter().for_each(rattle::allow);
    options.minutes.into_iter().for_each(|_| crate::check::whole());
    crate::check::trace(|| "start".to_string());
    options.budget.into_iter().for_each(crate::check::budget);
    if options.command == "setup" {
        stop_with_us()?;
        rattle::setup()?;
        setup::try_out()?;
        say("Rox is ready.");
        return Ok(0);
    }
    if options.command == "roxify" {
        return copied(options);
    }
    let visible: Visible = if options.has("--visible") {
        serde_json::from_reader(std::io::stdin()).map_err(|error| Unavailable(format!("--visible: {error}")))?
    } else {
        Visible::new()
    };
    let path = resolve(options.path.as_deref().unwrap_or(std::path::Path::new(".")));
    let is_other = !options.name.is_empty();
    // A list of a file's functions is about the crate's own text, so it needn't wait for the crates from elsewhere.
    let scripts = options.has("--build-scripts");
    let found =
        if options.command == "functions" && !is_other { krate::find_own(&path, &visible, scripts) } else { krate::find_with(&path, &visible, scripts) };
    let project = Arc::new(found?);
    let of = if is_other { krate::named(&project.closure(), &options.name, |c| &c.name)?.clone() } else { project.clone() };
    if !of.unread.is_empty() {
        return Err(Unavailable(format!("Rattle can't check {}: {}.", of.name, of.unread)));
    }
    let only = relative(&path, &of.folder);
    if options.command == "functions" {
        say(file::outline(&of, &only)?);
        return Ok(0);
    }
    if options.has("--listed") && !krate::lists(&visible, &of) {
        // The editor's list of this crate's files is old, and it would refuse an answer about other files. So nothing is proved for it.
        let report = check::unanswered(of.clone(), "The crate has other files than the ones that were listed, so nothing was checked.");
        say(serde_json::to_string_pretty(&report).map_err(|error| Unavailable(error.to_string()))?);
        return Ok(1);
    }
    let of_file = !is_other && path.extension().is_some_and(|e| e == "rs");
    let (mut report, late) = verify(&of, options, of_file.then(|| only.clone()))?;
    if is_other {
        report.workspace = check::digests(project.beside_only(&of));
    }
    if let Some(path) = &options.require_reviewed {
        let (found, review) = approvals::require_reviewed(path, &of, &report.functions)?;
        report.approvals = found;
        report.review = Some(review);
    } else if let Some(approved) = &options.approved {
        let digest = |file: &str, id: &str| {
            let verdict = report.functions.iter().find(|v| v.file == file && v.id == id)?;
            verdict.promise.as_ref()?["digest"].as_str().map(str::to_string)
        };
        report.approvals = approvals::compare(approved, &of, digest)?;
    }
    let (shown, passed) = assess(&report, of_file.then_some(&only));
    let portable = || {
        if let Some(place) = report.refused.first() {
            return Err(format!("Incomplete Rust check. Rox refused {} line {}. {}", place.file, place.line, place.message));
        }
        verdicts::listed(&of.unit, &of.from_home(""), &shown, &report)
    };
    if options.command == "verdicts" {
        let found = portable().map_err(Unavailable)?;
        say(found.write().trim_end());
        if let Some(why) = late {
            return Err(Unavailable(why));
        }
    } else if options.has("--json") {
        // One run supplies both the editor snapshot and the portable questions.
        let mut output = serde_json::to_value(&report).map_err(|e| Unavailable(e.to_string()))?;
        match portable() {
            Ok(list) => {
                output["verdicts_folder"] = json!(of.from_home(""));
                output["verdicts"] = json!(list);
            }
            Err(why) => output["verdicts_error"] = json!(why),
        }
        say(serde_json::to_string_pretty(&output).map_err(|e| Unavailable(e.to_string()))?);
    } else {
        if is_other {
            say(format!("{}, as {} uses it", of.name, path.display()));
        }
        show(&report, &of, &shown, start.elapsed().as_secs_f64());
    }
    // To look at nothing isn't a success. A person may have named `lib.rs` and meant the crate.
    if of_file && shown.is_empty() && (report.review.is_some() || report.approvals.is_empty()) && !report.functions.is_empty() {
        rattle::say(&format!("rox: {only} has no functions of its own. Name the crate's folder to see all {} in the crate.", report.functions.len()));
        return Ok(1);
    }
    Ok(u8::from(!passed))
}

/// A file limits the proof request. A required review always covers the crate.
fn assess<'a>(report: &'a Report, only: Option<&str>) -> (Vec<&'a Verdict>, bool) {
    let shown: Vec<_> = report.functions.iter().filter(|v| only.is_none_or(|file| v.file == file)).collect();
    let held = match &report.review {
        Some(review) => review.complete,
        None => report.approvals.iter().all(|each| ["approved", "not checked"].contains(&each.standing)),
    };
    let passed = held && report.refused.is_empty() && shown.iter().all(|v| verdicts::verdict(v) == "proved");
    (shown, passed)
}

/// Make a copy of a repository, and say what came of each crate.
fn copied_repo(from: &std::path::Path, to: &std::path::Path, build: &rattle::Build, may: roxify::May) -> Result<u8, Unavailable> {
    let tell = |member: &roxify::Member| match &member.made {
        Ok(made) => {
            let ((before, ..), (now, ..)) = (roxify::answers(&made.before), roxify::answers(&made.now));
            let changed = if made.changes.is_empty() { "as it was" } else { "changed" };
            say(format!("  {}: {} functions, {before} with an answer before, {now} now, {changed}", member.path, made.now.functions.len()));
        }
        Err(why) => say(format!("  {}: as it was, since {}", member.path, why.lines().next().unwrap_or_default())),
    };
    let made = roxify::roxify_repo(from, to, build, may, &tell)?;
    let changed = made.members.iter().filter(|m| m.made.as_ref().is_ok_and(|made| !made.changes.is_empty())).count();
    say(format!(
        "{} is a copy of {} at commit {}.",
        made.folder.display(),
        if made.origin.url.is_empty() { "the repository" } else { &made.origin.url },
        made.origin.commit
    ));
    say(format!("{changed} of its {} crates changed. ROXIFIED.md there says what came of each.", made.members.len()));
    say(
        "The copy builds as it is, so run its tests there. To use a crate of it elsewhere, name its folder with `path`, or push the copy and name it with `git`.",
    );
    Ok(0)
}

/// Make a copy of a crate, and say what that gained and how to use it.
fn copied(options: &Options) -> Result<u8, Unavailable> {
    stop_with_us()?;
    rattle::start()?;
    let build = |crates: &rattle::Crates| if options.has("--fresh") { rattle::build(crates) } else { memory::build(crates) };
    let path = options.path.clone().unwrap_or_else(|| ".".into());
    let may = roxify::May { smaller: options.has("--smaller"), scripts: options.has("--build-scripts") };
    if options.has("--repo") {
        return copied_repo(std::path::Path::new(&options.name), &path, &build, may);
    }
    let made = roxify::roxify(&options.name, &path, &build, may)?;
    let short = made.name.split(' ').next().unwrap_or_default();
    let counts = |report: &Report| {
        let (answered, safe, panics) = roxify::answers(report);
        format!("{} functions: {safe} safe, {} safe if those set aside are, {panics} with an answer about panics", report.functions.len(), answered - safe)
    };
    say(format!("{} is a copy of {}.", made.folder.display(), made.name));
    say(format!("  before  {}", counts(&made.before)));
    say(format!("  now     {}", counts(&made.now)));
    if let Some(place) = &made.unbuilt {
        say(format!("Rattle could check more of another copy, but `rustc` can't build that: {} line {}: {}", place.file, place.line, place.message));
    }
    for change in &made.changes {
        if !change.checked.is_empty() {
            say(format!("  {} line {}: checks what the original doesn't", change.file, roxify::numbers(&change.checked)));
        }
        let (methods, others): (Vec<_>, Vec<_>) = change.removed.iter().partition(|r| r.has_default);
        if !methods.is_empty() {
            let names: Vec<&str> = methods.iter().map(|r| r.words.as_str()).collect();
            say(format!("  {}: uses the default of the trait for {}", change.file, names.join(", ")));
        }
        for each in others {
            say(format!("  {} line {}: removed {}, so code that needs it doesn't build", change.file, each.line, each.words));
        }
    }
    let open: Vec<&Verdict> = made.now.functions.iter().filter(|v| !v.safe.starts_with("yes")).collect();
    if !open.is_empty() {
        say("There is still no proof for these. You can change them in the copy, and run `rox check` on it.");
        made.now.refused.iter().for_each(|place| say(format!("  {} line {}: {}", place.file, place.line, place.message)));
        let (why, silent): (Vec<_>, Vec<_>) = open.into_iter().partition(|v| !v.reasons.is_empty());
        why.iter().for_each(|v| say(format!("  {} line {}, {}: {}", v.file, v.line, v.name, v.reasons[0].message)));
        if !silent.is_empty() {
            say(format!("  {} more that depend on those", silent.len()));
        }
    }
    say("To build with the copy, and have Rox check it, add this to the Cargo.toml of your workspace, and run `cargo test`:");
    say(format!("\n[patch.crates-io]\n{} = {{ path = \"{}/{}\" }}\n", short, roxify::FOLDER, short));
    if made.changes.iter().any(|c| !c.checked.is_empty()) {
        say("Where the original has undefined behavior, the copy panics. It can be slower.");
    }
    Ok(0)
}

/// The mark and the words for a function. The mark goes by its verdict, as the editor's does.
fn label(verdict: &Verdict) -> (&'static str, String) {
    let mark = match verdicts::verdict(verdict) {
        "proved" => "✓",
        "partial" => "!",
        "unknown" => "?",
        _ => "✗",
    };
    let words = verdicts::sentence(verdict);
    let assumed = if verdict.assumes_type_parameters && words.contains("never panics") { " if its type parameters' methods don't" } else { "" };
    (mark, format!("{words}{assumed}"))
}

fn show(report: &Report, of: &krate::Crate, shown: &[&Verdict], seconds: f64) {
    let place = |file: &str, line: usize, message: &str| {
        say(format!("      line {line}: {message}"));
        let text = get(&of.files, file).map(|text| string(text)).unwrap_or_default();
        if let Some(code) = line.checked_sub(1).and_then(|i| text.lines().nth(i)) {
            say(format!("        {}", code.trim()));
        }
    };
    let width = shown.iter().map(|v| v.name.chars().count()).max().unwrap_or(0);
    let mut files: Vec<&str> = vec![];
    for verdict in shown {
        if !files.contains(&verdict.file.as_str()) {
            files.push(&verdict.file);
        }
    }
    for file in files {
        say(file);
        for verdict in shown.iter().filter(|v| v.file == file) {
            let (mark, words) = label(verdict);
            say(format!("  {mark} {:<width$}  {words}", verdict.name));
            for rule in verdict.rules.iter().filter(|r| r.proved == "callers") {
                say(format!("      callers: {}", rule.text));
            }
            for rule in &verdict.rules {
                match &rule.tested {
                    Some(examples::Tested { broken: Some(call), .. }) => say(format!("      wrong after `{call}`: {}", rule.text)),
                    Some(examples::Tested { held: Some(n), .. }) => say(format!("      tested, not proved, on {n} random calls: {}", rule.text)),
                    _ => {}
                }
            }
            for rule in verdict.rules.iter().filter(|r| r.proved == "yes" && !r.text.starts_with("panics")) {
                say(format!("      proved: {}", rule.text));
            }
            if let Some(example) = &verdict.example {
                let line = if example.line > 0 { format!(" (line {})", example.line) } else { String::new() };
                say(format!("      ran it: {}{line}", example.message));
            }
            for reason in &verdict.reasons {
                place(file, reason.line, &reason.message);
            }
        }
    }
    if !report.refused.is_empty() {
        say("Rox stopped here:");
        for item in &report.refused {
            say(format!("  {}", item.file));
            place(&item.file, item.line, &item.message);
        }
    }
    report.notes.iter().for_each(say);
    if report.notes.iter().any(|n| n.starts_with("Rattle gives no verdict on ") && !n.contains("procedural macro") && !n.contains("on this crate")) {
        say("`rox roxify NAME` makes a copy of a crate that you can change, and that your project can use in its place.");
    }
    for each in &report.approvals {
        let words = match each.standing {
            "approved" => "is the one that was approved",
            "changed" => "isn't the one that was approved",
            "gone" => "was approved and is gone",
            "missing" => "needs review. Read it in the editor, approve it and export the approved rules",
            _ => "wasn't compared, because its file isn't in this crate",
        };
        say(format!("The rule for `{}` in {} {words}.", each.function, each.file));
    }
    if let Some(review) = &report.review {
        if review.promises == 0 {
            say("Review failed. This crate has no caller-facing rules. Add an ensures, requires or panics rule to review.");
        } else {
            let status = if review.complete { "complete" } else { "incomplete" };
            say(format!(
                "Review {status}. {} of {} functions with caller-facing rules in this crate have matching approvals.",
                review.approved, review.promises
            ));
        }
    }
    let count = |is: &dyn Fn(&Verdict) -> bool| shown.iter().filter(|v| is(v)).count();
    let (all, never, supposed) = (shown.len(), count(&|v| v.panics == "never"), count(&|v| v.safe == "yes, if"));
    let mut parts = vec![format!("{} safe", count(&|v| v.safe == "yes"))];
    if supposed > 0 {
        parts.push(format!("{supposed} safe if those set aside are"));
    }
    parts.push(format!("{never} never panic{}", if never == 1 { "s" } else { "" }));
    let rules: Vec<_> = shown.iter().flat_map(|v| &v.rules).collect();
    let asked = rules.iter().filter(|r| !["not asked", "callers"].contains(&r.proved)).count();
    if asked > 0 {
        parts.push(format!("{} of {asked} rules proved", rules.iter().filter(|r| r.proved == "yes").count()));
    }
    say(format!("{all} function{}: {}. {seconds:.0} seconds.", if all == 1 { "" } else { "s" }, parts.join(", ")));
    say("This covers Rattle's build of the code, and not rustc's. Running out of stack or memory isn't covered.");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requiring_review_is_an_alternative_to_checking_an_export() {
        let read = |args: &str| Options::read(args.split_whitespace().map(str::to_string));
        for args in ["check . --require-reviewed file", "check --require-reviewed=file ."] {
            assert_eq!(read(args).unwrap().require_reviewed, Some("file".into()));
        }
        for args in [
            "check . --require-reviewed",
            "check . --require-reviewed --json",
            "check . --require-reviewed=",
            "check . --require-reviewed a --require-reviewed=b",
            "check . --approved a --require-reviewed b",
            "check . --require-reviewed=a --approved=b",
            "verdicts . --require-reviewed file",
        ] {
            assert!(read(args).is_err(), "{args}");
        }
    }

    #[test]
    fn a_file_limits_proof_but_does_not_limit_review() {
        let of = krate::Crate {
            root: "lib.rs".into(),
            files: vec![("lib.rs".into(), crate::source::text("fn a() {}")), ("b.rs".into(), crate::source::text("fn b() {}"))],
            ..Default::default()
        };
        let mut report = check::Check::new(Arc::new(of), None).finished();
        report.functions[0].safe = "yes";
        report.functions[0].panics = "never";
        report.review = Some(approvals::Review { promises: 2, approved: 2, complete: true });
        assert!(assess(&report, Some("lib.rs")).1);
        assert!(!assess(&report, None).1);
        report.review = Some(approvals::Review { promises: 2, approved: 1, complete: false });
        assert!(!assess(&report, Some("lib.rs")).1);
        report.approvals.push(approvals::Approval { file: "other.rs".into(), function: "b".into(), standing: "not checked" });
        report.review = None;
        assert!(assess(&report, Some("lib.rs")).1, "--approved tolerates an approval from another crate");
    }
}
