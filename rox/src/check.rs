//! Decide, for each function of a crate, whether it is safe, whether it can panic, and whether its rules hold.
//!
//! Rattle checks a function against its callees' promises. We make a private copy in which each function promises
//! never to panic, or to panic only when its rule says so. A function that breaks its promise loses it, and we
//! check again, now with its callers warned. We stop at the first build that proves all that is still promised.

use crate::agree::{Offer, agreeing};
use crate::conditions::{asks_env, settled, unwrapped};
use crate::cow::is_for_cow;
use crate::expand::macro_at;
use crate::explain;
use crate::file::{File, ids};
use crate::foresight::{self, AHEAD, Call, Id, Taken};
use crate::krate::{Crate, without_off_modules, without_paths};
use crate::pinned::is_for_pinned;
use crate::rattle::{Build, GUESS, Goal, Package, Problem, Verdicts, is_patient, late, minutes};
use crate::report::{Aside, Place, Reason, Report, RuleVerdict, Verdict};
use crate::rules::{self, Kind, Rule, Structs, sha256};
use crate::scripts::SET;
use crate::source::{
    Copy, Function, Text, blank, body_or_end, called, calls, closing, get, last, loops, macro_around, macros, put, says, string, text, thread_impls, tokens,
};
use crate::trial::Trial;
use crate::without::{self, Cuts, Lost, Source};
use crate::{Unavailable, examples, rounds};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const DIALECT: &str = "#![dialect(Rust)] ";
const ROOT: &str = "#![targets(\"x86_64-linux\")] ";
/// What reads an element in a rule, and where it comes from.
const ELEMENT: &str = "get_or";
const PROOF: &str = "proofs/Invariants.antt";
/// The rules that can show that code is safe.
const OF_SAFETY: [Kind; 3] = [Kind::Requires, Kind::Ensures, Kind::Invariant];
const DERIVES: &str = "#![total(derives)] ";
const INVARIANTS: &str = "from RattleGenerated.Prelude use ThisTarget
mod invariants ⦃this_target : ThisTarget⦄ where

from Rattle.THIS_CRATE.crate.given use GIVEN
from RattleGenerated.Prelude use
    false, length, pos, true, ◌%◌, ◌*◌, ◌*ℤ◌, ◌+◌, ◌+ℤ◌, ◌-◌, ◌-ℤ◌, ◌/◌, ◌<◌, ◌<ℤ◌, ◌↔◌, ◌≡◌, ◌≢◌, ◌≤◌, ◌≤ℤ◌, ◌⊎◌, ⊤
";

fn list<S: AsRef<str>>(names: impl IntoIterator<Item = S>) -> String {
    let mut once: Vec<String> = vec![];
    for name in names {
        let name = format!("`{}`", name.as_ref());
        if !once.contains(&name) {
            once.push(name);
        }
    }
    if once.len() > 4 {
        let others = format!("{} others", once.len() - 3);
        once.truncate(3);
        once.push(others);
    }
    match once.split_last() {
        Some((one, [])) => one.clone(),
        Some((end, first)) => format!("{} and {end}", first.join(", ")),
        None => String::new(),
    }
}

/// The report on a crate. With `ends`, also say which functions always return, which takes a few more builds.
///
/// With `tried`, also run the functions that may panic, to find an input that shows it.
pub fn check(of: Arc<Crate>, build: &Build, ends: bool, tried: bool) -> Result<Report, Unavailable> {
    check_again(of, build, ends, tried, None)
}

/// The same, guided by the last check of this crate, which left its rounds in the folder `past`. That saves time and changes no answer.
pub fn check_again(of: Arc<Crate>, build: &Build, ends: bool, tried: bool, past: Option<&Path>) -> Result<Report, Unavailable> {
    trace(|| "read".to_string());
    // As for a crate that is used: first with little time for a step, then in parts, and only then as a whole with the usual time.
    let mut first = Check::new(of.clone(), past);
    first.quick = if is_whole() || ends { 0 } else { QUICK };
    let mut checking = match first.run_through(build, ends) {
        Err(why) if why.0 == late() && !ends => match narrowed(&of, &BTreeMap::new(), past, build) {
            Some(part) => part,
            None if !is_whole() => Check::new(of, past).run_through(build, ends)?,
            None => return Err(why),
        },
        other => other?,
    };
    trace(|| "checked".to_string());
    if tried {
        checking.find_examples();
    }
    Ok(checking.finished())
}

/// What there is to say of a crate that Rattle has no answer about: each function without a verdict, and `why` as the place where Rox stopped.
pub fn unanswered(of: Arc<Crate>, why: &str) -> Report {
    let root = of.root.clone();
    let mut report = Check::new(of, None).finished();
    report.refused.push(Place { file: root, line: 1, message: why.to_string() });
    report
}

/// A function, with what we know about it. Its place in `Check::entries` stands for it.
struct Entry {
    file: usize,
    function: Function,
    rules: Vec<Rule>,
    verdict: Verdict,
}

/// A function whose loops need an entry in the proof file.
struct Given {
    of: usize,
    name: String,
    invariants: Vec<(String, String)>,
    measures: Vec<(String, String)>,
}

pub struct Check {
    of: Arc<Crate>,
    /// The check of each crate that this one uses, by its name and version.
    others: BTreeMap<String, Arc<Check>>,
    /// Those of them that Rattle could read, by the name that this crate has for each.
    present: Vec<(String, Arc<Crate>)>,
    /// The names that need one that it couldn't read, and what we leave out for them.
    lost: Option<Lost>,
    /// The methods whose call could reach another one in Rattle. See `through.rs`.
    unlike: BTreeSet<String>,
    cuts: Cuts,
    /// The crates that Rattle couldn't read, and what the others lost.
    absent: Vec<(String, Arc<Crate>)>,
    /// Files where Rattle stopped at something that a `cfg` turns off. Their copies go without what is off.
    settled: BTreeSet<usize>,
    /// Each place outside a body that Rattle can't read, by its file and offset.
    unread: Vec<(String, usize)>,
    /// The seconds that Rattle gets for one step, if this is a try with part of a crate that was late.
    quick: u32,
    /// Those of them where Rattle asks to delete a method, since its trait has one ready-made.
    overrides: BTreeSet<(String, usize)>,
    /// The plain copy that Rattle took, and the marked one if it did.
    proved: Option<[Arc<Package>; 2]>,
    files: Vec<File>,
    entries: Vec<Entry>,
    /// The entry of the first function of each file.
    firsts: Vec<usize>,
    /// Functions that may panic.
    open: BTreeSet<usize>,
    /// Rules that aren't proved, by their function and their place among its rules.
    dropped: BTreeSet<(usize, usize)>,
    const_eval: bool,
    /// Functions whose bodies Rattle can't prove safe or can't read.
    aside: BTreeSet<usize>,
    /// Each `unsafe impl` of `Send` or `Sync` that Rattle can't confirm, by its file, start and end.
    unshared: Vec<((usize, usize, usize), String)>,
    /// Functions that have to end, once we know which never panic.
    ending: BTreeSet<usize>,
    fields: Structs,
    /// Whether each type is marked for its derives, and not the crate.
    each_type: bool,
    built_each_type: bool,
    /// Types whose derives we ask nothing of.
    partial: BTreeSet<(usize, usize)>,
    /// Those of them that the last copy had.
    built_partial: BTreeSet<(usize, usize)>,
    /// Functions that Rattle takes only without a mark.
    unmarked: BTreeSet<usize>,
    /// Whether what is safe is worked out with the rules too. Before that, the plain copy has none.
    guided: bool,
    /// Files that Rattle takes only without marks.
    plain: BTreeSet<usize>,
    /// The name of each copy, and the last package that we asked about under it.
    names: [String; 2],
    built: Verdictless,
    /// Each copy of a file, by its path, with its file.
    plain_copies: Copies,
    copies: Copies,
    /// The function that each line of the proof file is for.
    invariant_lines: BTreeMap<usize, usize>,
    /// The functions whose invariants we try one by one, and those that had such a trial.
    trials: BTreeMap<usize, Trial>,
    tried: BTreeSet<usize>,
    past: Option<PathBuf>,
    /// What each round of the last check took back, and all that had been taken back at each round of this one.
    expected: Vec<Taken>,
    rounds: Vec<Taken>,
    /// Answers about copies that we may come to ask about.
    guessed: Vec<(Arc<Package>, crate::rattle::Verdict)>,
    /// Whether a macro's calls may be replaced by what they write, and the crate with that done, if it has to be.
    lays_out: bool,
    /// Whether Rattle took too long on this crate.
    is_late: bool,
    /// Why there is no verdict on this crate, though Rattle may read it: it failed without naming a place, or its turn didn't come in time.
    broke: Option<String>,
    laid_out: Option<Arc<Crate>>,
    report: Report,
}

type Copies = Vec<(String, (usize, Copy))>;
type Verdictless = BTreeMap<String, Arc<Package>>;
/// How Rattle asks to delete a method, since its trait has one ready-made that nothing may replace.
const OVERRIDE: &str = "delete this override";
/// How a note begins that says what the rest then assumes.
const OVERRIDES: &str = "This also assumes that a method does the same as the ready-made one that it replaces: ";

/// What `pinned.rs` and `cow.rs` do to an impl.
const PINNED: &str = "Rattle has no impl for every pinned pointer, so Rox checked those for `Pin<&mut T>` and `Pin<Box<T>>`.";
const COWS: &str = "Rattle has no impl for every `Cow<T>`, so Rox checked those with `T: Clone`, and none for a `Cow<str>` or a `Cow` of a slice.";

/// For `ROX_TRACE`: a line with the seconds since the first one, to see where a check spends its time.
pub fn trace(what: impl FnOnce() -> String) {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    if std::env::var_os("ROX_TRACE").is_some() {
        eprintln!("{:7.1} {}", START.get_or_init(std::time::Instant::now).elapsed().as_secs_f64(), what());
    }
}

/// When the check has to stop asking about more crates, in seconds since 1970, and the minutes that it was given. 0 is never.
static BUDGET: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Ask about the crates that this one uses for so many minutes from now, and then go on with what there is.
pub fn budget(minutes: u32) {
    BUDGET.store((now() + 60 * u64::from(minutes)) << 16 | u64::from(minutes.min(0xffff)), std::sync::atomic::Ordering::Relaxed);
    // A check can sit in one question for a long time, behind another check or in a slow proof. So that question ends too.
    std::thread::spawn(|| {
        loop {
            std::thread::sleep(std::time::Duration::from_secs(2));
            if over_budget().is_some() && ASKING.load(std::sync::atomic::Ordering::Relaxed) > 0 {
                crate::rattle::stop();
            }
        }
    });
}

/// How many checks are asking about the crates that they use. Only then does the end of the budget stop Rattle.
static ASKING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

const TOO_LONG: &str = "Rattle needs too long for all of ";

/// The seconds for one step of a part of a crate. The whole of `serde_core` got no answer in 15 minutes, and all but one file of it in one.
const QUICK: u32 = 60;

/// A crate that was late, without the impls and functions that make it so, and with what needs them left out. First all of them go.
/// Then half of them at a time come back, as long as Rattle still answers in time, and after `TRIES` questions the rest stays out.
/// So an impl that Rattle can't get through costs the crate that impl, and not every verdict on it and on the crates that use it.
fn narrowed(of: &Arc<Crate>, others: &BTreeMap<String, Arc<Check>>, past: Option<&Path>, ask: &Build) -> Option<Check> {
    let without = |parts: &[(String, usize)]| {
        let mut checking = Check::new(of.clone(), past);
        (checking.others, checking.unread, checking.quick) = (others.clone(), parts.to_vec(), QUICK);
        trace(|| format!("{} without {} parts", of.name, parts.len()));
        let done = over_budget().is_none() && checking.run(ask, false).is_ok();
        trace(|| format!("  {done} {:?}", checking.report.refused.iter().map(|p| format!("{} {}: {}", p.file, p.line, p.message)).collect::<Vec<_>>()));
        Some(checking).filter(|part| done && part.proved.is_some())
    };
    let all = Check::new(of.clone(), past).parts();
    without(&all).filter(|_| !all.is_empty())?;
    let (mut out, mut waiting, mut tries) = (Vec::<(String, usize)>::new(), vec![all], 0);
    while let Some(some) = waiting.pop() {
        let rest: Vec<(String, usize)> = out.iter().chain(waiting.iter().flatten()).cloned().collect();
        // With nothing out it is the whole crate, which was late.
        let asks = !rest.is_empty() && tries < TRIES;
        tries += usize::from(asks);
        if asks && without(&rest).is_some() {
            continue; // these can stay in the crate
        }
        if some.len() == 1 || !asks && !rest.is_empty() {
            out.extend(some);
        } else {
            let (first, second) = some.split_at(some.len() / 2);
            waiting.extend([second.to_vec(), first.to_vec()]);
        }
    }
    let mut part = without(&out)?;
    let files: BTreeSet<&String> = out.iter().map(|(file, _)| file).collect();
    part.note(format!(
        "{TOO_LONG}{}. Rox left out {} of its impls and functions, in {}, with what needs them, and checked the rest.",
        if of.name.is_empty() { "this crate" } else { &of.name },
        out.len(),
        list(files)
    ));
    Some(part)
}

/// Whether `--minutes` was given. Then each crate is tried as a whole with that time, and one that is late isn't tried in parts first.
static WHOLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn whole() {
    WHOLE.store(true, std::sync::atomic::Ordering::Relaxed);
}

fn is_whole() -> bool {
    WHOLE.load(std::sync::atomic::Ordering::Relaxed)
}

/// How many times `narrowed` asks, after the first. Each can take minutes.
const TRIES: usize = 12;

fn unreached(minutes: u64) -> String {
    format!("the {minutes} minutes of `--budget` ended before Rattle had an answer about it. Check again to go on from here")
}

/// The minutes of the budget, if they are over.
fn over_budget() -> Option<u64> {
    let set = BUDGET.load(std::sync::atomic::Ordering::Relaxed);
    (set != 0 && now() >= set >> 16).then_some(set & 0xffff)
}

/// How `rattle.rs` begins what it says of a crate that failed with no place in its files.
const NOWHERE: &str = "Rattle failed without naming a place in the file.";
const PLAIN: usize = 0;
const MARKED: usize = 1;

/// Errors that only a function's body can have, wherever Rattle puts them.
const OF_A_BODY: [&str; 1] = ["a borrowed value doesn't live long enough"];

impl Check {
    pub fn new(of: Arc<Crate>, past: Option<&Path>) -> Check {
        let files: Vec<File> = of.files.iter().map(|(name, text)| File::new(name, text, &of)).collect();
        let fields = rules::structs(files.iter().map(|f| f.text.as_slice()));
        let mut report = Report::new(of.folder.to_string_lossy().into_owned(), &of.features, digests(of.texts()));
        report.generated = digests(&of.generated);
        report.uses = of.packages();
        let (mut entries, mut firsts) = (vec![], vec![]);
        for (i, file) in files.iter().enumerate() {
            firsts.push(entries.len());
            let kept = settled(&file.plain, &of.features, of.wrappers());
            let items = tokens(&kept);
            report.refused.extend(asks_env(&items).map(|at| Place {
                file: file.name.clone(),
                line: file.line(items[at].start),
                message: "Rox can't tell what this `cfg` leads to, and Rattle has another `target_env` than Cargo.".to_string(),
            }));
            let (found, wrong) = rules::read(&file.text, &file.functions, &fields);
            report.refused.extend(wrong.into_iter().map(|(line, message)| Place { file: file.name.clone(), line, message }));
            for ((function, id), rules) in file.functions.iter().zip(ids(&file.functions)).zip(found) {
                let asked = |r: &Rule| if r.kind == Kind::Decreases { "not asked" } else { "unknown" };
                let shown = rules.iter().map(|r| RuleVerdict { line: r.line, text: r.text.clone(), proved: asked(r), tested: None }).collect();
                let promise = rules::promise(&file.text, function, &rules, &fields);
                let verdict = Verdict { rules: shown, promise, ..unknown(file, function, function.name.clone(), id) };
                entries.push(Entry { file: i, function: function.clone(), rules, verdict });
            }
        }
        let key = format!("c{}", &sha256(format!("{}/{}", of.folder.display(), of.root).as_bytes())[..12]);
        Check {
            expected: past.map(|folder| foresight::load(&folder.join(format!("rounds-{key}.json")))).unwrap_or_default(),
            past: past.map(Path::to_path_buf),
            rounds: vec![],
            guessed: vec![],
            lays_out: false,
            is_late: false,
            broke: None,
            laid_out: None,
            names: [format!("{key}_safe"), format!("{key}_calm")],
            of,
            files,
            entries,
            firsts,
            fields,
            report,
            others: BTreeMap::new(),
            present: vec![],
            lost: None,
            unlike: BTreeSet::new(),
            cuts: vec![],
            absent: vec![],
            settled: BTreeSet::new(),
            unread: vec![],
            quick: 0,
            overrides: BTreeSet::new(),
            proved: None,
            open: BTreeSet::new(),
            dropped: BTreeSet::new(),
            const_eval: false,
            aside: BTreeSet::new(),
            unshared: vec![],
            ending: BTreeSet::new(),
            each_type: false,
            built_each_type: false,
            partial: BTreeSet::new(),
            built_partial: BTreeSet::new(),
            unmarked: BTreeSet::new(),
            guided: false,
            plain: BTreeSet::new(),
            built: BTreeMap::new(),
            plain_copies: vec![],
            copies: vec![],
            invariant_lines: BTreeMap::new(),
            trials: BTreeMap::new(),
            tried: BTreeSet::new(),
        }
    }

    /// Rattle proves things about a build where an overflow panics, `debug_assert!` runs and a panic ends the program. Cargo's own profiles aren't such builds.
    /// Safe Rust stays safe in any build. But unsafe code may count on one of these, and an overflow that wraps gives a value that no `ensures` is about.
    fn limits(&self) -> Vec<String> {
        const BUILD: &str =
            "only for a build with `overflow-checks = true`, `debug-assertions = true` and `panic = \"abort\"`, which Cargo's profiles don't set by themselves";
        let has_unsafe = |of: &Crate| of.files.iter().any(|(_, text)| tokens(text).iter().any(|t| t.is("unsafe")));
        let mut found = vec![];
        if self.entries.iter().any(|e| e.verdict.safe.starts_with("yes")) {
            let mut names: Vec<String> = self.uses().iter().filter(|c| has_unsafe(&c.of)).map(|c| format!("`{}`", c.of.name)).collect();
            names.sort();
            if has_unsafe(&self.of) {
                names.insert(0, "this crate".to_string());
            }
            if !names.is_empty() {
                found.push(format!("There is unsafe code in {}. \"Safe\" holds {BUILD}.", names.join(", ")));
            }
        }
        let keeps =
            |e: &Entry| e.verdict.panics != "never" && e.rules.iter().zip(&e.verdict.rules).any(|(rule, is)| rule.kind == Kind::Ensures && is.proved == "yes");
        if self.entries.iter().any(keeps) {
            found.push(format!("An `ensures` of a function that may panic holds {BUILD}."));
        }
        if self.entries.is_empty() && self.report.refused.is_empty() {
            found.push("There are no functions with a body here, so Rox had nothing to prove. Those that a macro writes aren't listed.".to_string());
        }
        found
    }

    pub fn finished(mut self) -> Report {
        let limits = self.limits();
        self.report.notes.extend(limits);
        self.report.functions = self.entries.into_iter().map(|e| e.verdict).collect();
        self.report
    }

    /// What Rattle puts before the names of a file's functions.
    fn module(&self, file: usize) -> String {
        let name = &self.files[file].name;
        if *name == self.of.root { String::new() } else { self.of.marked_name(name).trim_end_matches(".rt").replace('/', "-") + "-" }
    }

    /// Each impl and function of the crate that is no part of another item or of a macro, by its file and offset.
    /// These are what `narrowed` can take out: Rox knows how to leave one out with what needs it.
    fn parts(&self) -> Vec<(String, usize)> {
        let mut found = vec![];
        for file in &self.files {
            let items = tokens(&file.text);
            let mut at = 0;
            while at < items.len() {
                let block = || body_or_end(&items, at).filter(|&b| items[b].is("{")).map(|b| closing(&items, b));
                if items[at].is("macro_rules") && at + 3 < items.len() {
                    at = closing(&items, at + 3);
                } else if items[at].is("impl") || items[at].is("fn") {
                    found.push((file.name.clone(), items[at].start));
                    at = block().unwrap_or(at);
                } else if items[at].is_in(&["trait", "struct", "enum", "union", "static", "const"]) || items[at].is("!") {
                    // Not one of these, nor what is in it. A module's own items are looked at.
                    at = block().or_else(|| body_or_end(&items, at)).unwrap_or(at);
                }
                at += 1;
            }
        }
        found
    }

    fn note(&mut self, note: impl Into<String>) {
        let note = note.into();
        trace(|| format!("note {}: {note}", self.of.name));
        self.report.notes.push(note);
    }

    /// Run the check. If Rattle refuses what a macro writes, it can't say for which call. Then we start again with what each call writes.
    fn run_through(mut self, build: &Build, ends: bool) -> Result<Check, Unavailable> {
        let (first, past, quick) = (self.of.clone(), self.past.clone(), self.quick);
        let again = |of: Arc<Crate>, others: &BTreeMap<String, Arc<Check>>, lays_out: bool| {
            let mut next = Check::new(of, past.as_deref());
            (next.others, next.lays_out, next.quick) = (others.clone(), lays_out, quick);
            next
        };
        self.lays_out = true;
        self.run(build, ends)?;
        while let Some(of) = self.laid_out.take() {
            self = again(of, &self.others, true);
            self.run(build, ends)?;
        }
        if self.proved.is_none() && !Arc::ptr_eq(&self.of, &first) {
            self = again(first, &self.others, false);
            self.run(build, ends)?;
        }
        Ok(self)
    }

    fn run(&mut self, build: &Build, ends: bool) -> Result<(), Unavailable> {
        if self.files.iter().zip(&self.of.files).any(|(file, (_, whole))| file.plain != *whole) {
            self.note("Test code was left out.");
        }
        if !self.check_others(build)? {
            return Ok(());
        }
        trace(|| format!("build {}", self.of.name));
        let mut results = self.build(build, &[PLAIN, MARKED])?;
        loop {
            let result = &results[&self.names[PLAIN]];
            let problems = &result.problems;
            // Rattle refuses what it can't read before it proves anything. Once it reads all of the crate, the rules can help.
            let helps = |rules: bool| !self.guided && rules && problems.iter().all(|p| !p.goals.is_empty());
            if result.proved && self.trials.is_empty() && !helps(self.has_rule(&[Kind::Requires])) {
                break;
            } else if helps(self.has_rule(&OF_SAFETY)) {
                self.guided = true;
            } else if !self.const_eval && problems.iter().any(|p| p.message.contains("const_eval")) {
                // Its constants run another crate's functions. That costs time, so we ask only when it is needed.
                self.const_eval = true;
            } else {
                let (moved, rest) = if self.guided { self.go_on_trying(problems, true) } else { (false, problems.clone()) };
                if (!moved || !rest.is_empty()) && !result.proved && !self.set_aside(&rest) {
                    return Ok(());
                }
            }
            results = self.build(build, &[PLAIN, MARKED])?;
        }
        self.say_safe();
        let mut result = results.remove(&self.names[MARKED]).unwrap_or_else(|| unreachable!("each package has a verdict"));
        while !result.proved || !self.trials.is_empty() {
            let (moved, rest) = self.go_on_trying(&result.problems, false);
            let before = (self.taken_back(), self.each_type);
            let stuck: Vec<String> = rest.iter().filter_map(|problem| self.learn(problem)).collect();
            if !stuck.is_empty() || !moved && before == (self.taken_back(), self.each_type) {
                if result.proved {
                    break;
                }
                let why = stuck.into_iter().next().unwrap_or("Rattle failed without saying where.".to_string());
                self.note(format!("Rox couldn't confirm the rest: {why}"));
                break;
            }
            result = self.build_marked(build)?;
        }
        let built = |which: usize| self.built[&self.names[which]].clone();
        self.proved = Some([built(PLAIN), built(if result.proved { MARKED } else { PLAIN })]);
        self.conclude(result.proved);
        self.keep_rounds();
        if ends && result.proved {
            self.find_ending(build)?;
        }
        Ok(())
    }

    /// The impls that Rox wrote for fewer types than the author did, as a sentence and the functions in them.
    fn narrower(&self) -> Vec<(&'static str, Vec<usize>)> {
        let mut found = vec![];
        for (of, is_one) in [(PINNED, is_for_pinned as fn(&[char]) -> bool), (COWS, is_for_cow)] {
            let (mut keys, mut is_any) = (vec![], false);
            for (i, file) in self.files.iter().enumerate() {
                let items = tokens(&file.text);
                for at in (0..items.len()).filter(|&at| items[at].is("impl")) {
                    let Some(block) = body_or_end(&items, at).filter(|&b| items[b].is("{")) else { continue };
                    if is_one(&file.text[items[at].start..items[block].start]) {
                        let within = items[at].start..items[closing(&items, block)].end;
                        is_any = true;
                        keys.extend((0..self.entries.len()).filter(|&key| self.entries[key].file == i && within.contains(&self.entries[key].function.start)));
                    }
                }
                is_any |= is_one(&file.text);
            }
            if is_any {
                found.push((of, keys));
            }
        }
        found
    }

    /// The macros of this crate that write functions with a body and are called here.
    fn written_by_macros(&self) -> BTreeSet<String> {
        let own: BTreeSet<String> =
            self.files.iter().flat_map(|file| macros(&file.plain)).filter(|(_, functions)| !functions.is_empty()).map(|(name, _)| name).collect();
        let is_called = |name: &String| {
            self.files.iter().any(|file| {
                let items = tokens(&file.plain);
                (0..items.len()).any(|i| says(&items, i, &[name, "!"]))
            })
        };
        own.into_iter().filter(is_called).map(|name| name + "!").collect()
    }

    fn say_safe(&mut self) {
        let supposes = self.supposes();
        let narrow = self.narrower();
        for key in 0..self.entries.len() {
            if !self.is_aside(key) {
                let is_narrow = narrow.iter().any(|(_, keys)| keys.contains(&key));
                self.entries[key].verdict.safe = if supposes || is_narrow { "yes, if" } else { "yes" };
            }
        }
        for (of, keys) in narrow {
            let names: BTreeSet<&String> = keys.iter().filter(|key| !self.is_aside(**key)).map(|&key| &self.entries[key].verdict.id).collect();
            let which = if names.is_empty() { "what a macro writes there".to_string() } else { list(names) };
            self.note(format!("{of} This assumes that the same holds for the rest, in {which}."));
        }
        let written = self.written_by_macros();
        if !written.is_empty() {
            self.note(format!("The functions that these macros write aren't listed, and nothing is said about their panics: {}.", list(written)));
        }
        if self.files.iter().any(|file| tokens(&file.plain).windows(2).any(|w| w[0].is("?") && w[1].is("Sized"))) {
            self.note("Where a type parameter has `?Sized`, this is about types with a size. In Rattle, none can be a `str`, a slice or a `dyn`.");
        }
        if is_patient() {
            self.note(format!("Rattle could take {} minutes for one step here, and not the usual 5.", minutes()));
        }
        if !supposes {
            return;
        }
        let own = self.aside.iter().map(|&key| &self.entries[key].verdict);
        let mut found: Vec<Aside> = own.map(|v| Aside { file: v.file.clone(), id: v.id.clone(), line: None, other: None }).collect();
        for ((file, start, _), words) in &self.unshared {
            let file = &self.files[*file];
            found.push(Aside { file: file.name.clone(), id: words.clone(), line: Some(file.line(*start)), other: None });
        }
        for (other, id) in self.others_aside() {
            found.push(Aside { file: String::new(), id: format!("{other}::{id}"), line: None, other: Some(other) });
        }
        let are = if found.len() == 1 { "is" } else { "are" };
        self.note(format!("This assumes that {} {are} safe, which Rox couldn't confirm.", list(found.iter().map(|each| &each.id))));
        self.say_overrides();
        self.report.aside = found;
    }

    /// Code can reach an override without a call by its name, as `sum` goes through `fold`. Rattle goes by the ready-made method there.
    fn say_overrides(&mut self) {
        let own = self.overrides.iter().filter_map(|(file, at)| {
            let entries = self.entries.iter().filter(|e| self.files[e.file].name == *file && e.function.end > *at);
            entries.min_by_key(|e| e.function.end).map(|e| e.verdict.id.clone())
        });
        let names: BTreeSet<String> = own.collect();
        let of_others = self.others.iter().filter(|(_, each)| each.report.notes.iter().any(|note| note.starts_with(OVERRIDES))).map(|(name, _)| name.clone());
        let of_others: Vec<String> = of_others.collect();
        if !names.is_empty() {
            self.note(format!("{OVERRIDES}{}.", list(names)));
        }
        if !of_others.is_empty() {
            self.note(format!("{OVERRIDES}some in {}.", list(of_others)));
        }
    }

    /// Check the crates that this one uses, those that don't use each other at once. False if we can't go on.
    fn check_others(&mut self, build: &Build) -> Result<bool, Unavailable> {
        let mut waiting: Vec<Arc<Crate>> = self.of.closure().into_iter().filter(|c| !self.others.contains_key(&c.name)).collect();
        // Only the check that asks about other crates has some here: each of those gets the answers about the ones below it.
        let asks = !waiting.is_empty();
        ASKING.fetch_add(usize::from(asks), std::sync::atomic::Ordering::Relaxed);
        let done = self.check_each(&mut waiting, build);
        ASKING.fetch_sub(usize::from(asks), std::sync::atomic::Ordering::Relaxed);
        done?;
        self.settle_others()
    }

    fn check_each(&mut self, waiting: &mut Vec<Arc<Crate>>, build: &Build) -> Result<(), Unavailable> {
        let mut waiting = std::mem::take(waiting);
        while !waiting.is_empty() {
            // Out of time: the crates that are left count as ones without a verdict, and what Rox remembers makes the next check go further.
            if let Some(minutes) = over_budget() {
                for each in waiting.drain(..) {
                    let mut without = Check::new(each, None);
                    without.broke = Some(unreached(minutes));
                    self.others.insert(without.of.name.clone(), Arc::new(without));
                }
                break;
            }
            let names: Vec<String> = waiting.iter().map(|c| c.name.clone()).collect();
            let (ready, rest): (Vec<_>, Vec<_>) = waiting.into_iter().partition(|c| !c.uses.iter().any(|(_, used)| names.contains(&used.name)));
            if ready.is_empty() {
                return Err(Unavailable("Two crates use each other.".to_string()));
            }
            let job = |each: Arc<Crate>| {
                let (others, past) = (self.others.clone(), self.past.clone());
                move |ask: &Build| {
                    let mut checking = Check::new(each, past.as_deref());
                    // First with little time for a step. One that is late is tried in parts, and only then as a whole with the usual time.
                    (checking.others, checking.quick) = (others, if is_whole() { 0 } else { QUICK });
                    if !checking.of.unread.is_empty() {
                        return Ok(checking);
                    }
                    let (of, others) = (checking.of.clone(), checking.others.clone());
                    checking.run_through(ask, false).or_else(|why| {
                        // Rattle can fail on one crate, as when it looks for a file of it in the wrong place. That is no reason to stop.
                        let first = |said: &str| said.lines().find(|l| !l.trim().is_empty()).unwrap_or_default().trim().trim_end_matches('.').to_string();
                        let broke = why.0.strip_prefix(NOWHERE).map(|said| format!("Rattle failed on it: {}", first(said)));
                        let broke = over_budget().map(unreached).or(broke);
                        if why.0 == late()
                            && broke.is_none()
                            && let Some(part) = narrowed(&of, &others, past.as_deref(), ask)
                        {
                            return Ok(part);
                        }
                        if why.0 == late() && broke.is_none() && !is_whole() {
                            let mut whole = Check::new(of.clone(), past.as_deref());
                            whole.others = others.clone();
                            trace(|| format!("{} as a whole", of.name));
                            match whole.run_through(ask, false) {
                                Ok(whole) => return Ok(whole),
                                Err(why) if why.0 != late() => return Err(why),
                                Err(_) => {}
                            }
                        }
                        if why.0 != late() && broke.is_none() {
                            return Err(why);
                        }
                        // The crates that use it can do without, as with one that Rattle can't read.
                        let mut without = Check::new(of, None);
                        (without.others, without.is_late, without.broke) = (others, broke.is_none(), broke);
                        Ok(without)
                    })
                }
            };
            for checked in rounds::run(ready.into_iter().map(job).collect(), build) {
                let checked: Check = checked?;
                self.others.insert(checked.of.name.clone(), Arc::new(checked));
            }
            waiting = rest;
        }
        Ok(())
    }

    /// With the answers about the crates that this one uses: leave out what needs one without a verdict. False if we can't go on.
    fn settle_others(&mut self) -> Result<bool, Unavailable> {
        let (present, absent): (Vec<_>, Vec<_>) = self.of.uses.iter().cloned().partition(|(_, c)| self.others[&c.name].proved.is_some());
        self.present = present;
        self.absent = absent;
        trace(|| format!("settle {}", self.of.name));
        self.unlike = self.of.unlike();
        trace(|| format!("unlike {}", self.of.name));
        let needs_none = self.absent.is_empty() && self.uses().iter().all(|c| c.lost.is_none());
        if !needs_none && !self.leave_out_crates() || needs_none && !self.leave_out_unlike() {
            return Ok(false);
        }
        trace(|| format!("left out {}", self.of.name));
        if self.of.script {
            let name = if self.of.name.is_empty() { "This crate" } else { &self.of.name };
            self.note(if self.of.out.is_none() {
                format!("{name} has a build script, which Rox didn't run. A `cfg` that it sets is taken to be off.")
            } else {
                let set: Vec<String> = self.report.cfgs.iter().map(|cfg| format!("`{cfg}`")).collect();
                let which = if set.is_empty() { "It set no `cfg`".to_string() } else { format!("It set {}", set.join(", ")) };
                format!("{name} has a build script, which ran with the Rust that is here. {which}, and this is about the code for that.")
            });
        }
        let used = self.uses();
        for note in used.iter().flat_map(|each| &each.report.notes).filter(|note| note.contains("build script") || note.starts_with(TOO_LONG)) {
            if !self.report.notes.contains(note) {
                self.note(note);
            }
        }
        if !used.is_empty() && self.of.name.is_empty() {
            let mut names: Vec<&str> = used.iter().map(|each| each.of.name.as_str()).collect();
            names.sort();
            self.note(format!("Checked together with {}.", names.join(", ")));
        }
        Ok(true)
    }

    /// Leave out the calls that could reach another method in Rattle. False if we can't.
    fn leave_out_unlike(&mut self) -> bool {
        if self.unlike.is_empty() && self.unread.is_empty() {
            return true;
        }
        // With no such call, this is a try with part of a crate that was late.
        let names = if self.unlike.is_empty() { "what Rattle needs too long for" } else { "a call that could mean another method in Rattle" };
        if let Err((place, why)) = self.leave_out(names) {
            self.report.refused.push(Place { message: format!("this could call another method in Rattle, and Rox can't leave it out: {why}"), ..place });
            self.note("So nothing here is confirmed.");
            return false;
        }
        true
    }

    /// Leave out what needs a crate that we don't have, or what those that we have lost themselves. False if we can't.
    fn leave_out_crates(&mut self) -> bool {
        let absent = self.absent.clone();
        let partly: Vec<String> = self.uses().iter().filter(|c| c.lost.is_some()).map(|c| c.of.name.clone()).collect();
        let names = if absent.is_empty() { format!("what was left out of {}", list(partly)) } else { list(absent.iter().map(|(name, _)| name)) };
        for (_, each) in &absent {
            let why = match &each.unread {
                _ if self.others[&each.name].is_late => format!(". {}", late()),
                _ if self.others[&each.name].broke.is_some() => {
                    format!(", because {}.", self.others[&each.name].broke.as_deref().unwrap_or_default())
                }
                unread if unread.is_empty() => ".".to_string(),
                unread => format!(", because {unread}."),
            };
            let first = self.others[&each.name].report.refused.first().filter(|_| each.unread.is_empty());
            let place = first.map(|p| format!(" {} line {}: {}.", p.file, p.line, p.message)).unwrap_or_default();
            self.note(format!("Rattle gives no verdict on {}{why}{place}", each.name));
        }
        if let Err((place, why)) = self.leave_out(&names) {
            self.report.refused.push(Place { message: format!("this needs {names}, and Rox can't leave it out: {why}"), ..place });
            self.note("So nothing here is confirmed.");
            return false;
        }
        if !self.aside.is_empty() || self.cuts.iter().any(|(_, cuts)| !cuts.is_empty()) {
            self.note(format!("Rox left out what needs {names}, and checked the rest."));
        }
        true
    }

    /// Work out afresh what to leave out. If we can't, say where and why, and change nothing.
    fn leave_out(&mut self, names: &str) -> Result<(), (Place, String)> {
        let mut before = Lost { given: self.of.gives().into(), overrides: self.overrides.clone(), ..Lost::default() };
        before.needed.extend(self.unlike.iter().map(|name| (crate::needing::ANY.to_string(), name.clone())));
        for lost in self.uses().iter().filter_map(|c| c.lost.as_ref()).map(Lost::passed_on) {
            before.methods.extend(lost.methods);
            for (name, methods) in lost.traits {
                before.traits.entry(name).or_default().extend(methods);
            }
            before.own_methods.extend(lost.own_methods);
            before.gone.extend(lost.gone);
        }
        for (name, each) in &self.present {
            // It can pass on what it uses itself.
            let each = &self.others[&each.name];
            let names = [each.clone()].into_iter().chain(each.uses()).filter_map(|c| Some(c.lost.as_ref()?.passed_on().names)).flatten().collect();
            before.outside.insert(name.clone(), names);
        }

        // A macro can name a module, so we look in every file that is there, and not only in those we know of.
        let missing: Vec<(String, Vec<Source>)> = self.absent.iter().map(|(name, each)| (name.clone(), sources(each))).collect();
        let files: Vec<(&str, &[char])> = self.files.iter().map(|f| (f.name.as_str(), f.text.as_slice())).collect();
        let others = |name: &str| get(&self.of.uses, name).map(sources).unwrap_or_default();
        // A loss goes from a crate to those that use it, so the used ones come first, and fewer rounds are needed.
        let all = self.of.below_first();
        // What a crate was last asked with. It says the same again while nothing more is gone.
        let mut asked = vec![usize::MAX; all.len() + 1];
        let found = loop {
            // A type that lost a trait can lack those that need it in any crate, and `needing` adds these.
            while asked.iter().any(|size| *size != before.gone.len()) {
                for (each, asked) in all.iter().chain([&self.of]).zip(&mut asked) {
                    let size = before.gone.len();
                    if std::mem::replace(asked, size) != size {
                        before.needed.extend(each.needing(&mut before.gone, &before.given));
                    }
                }
            }
            let found = without::without_from(&files, &missing, &self.unread, before.clone(), &others).map_err(|stop| {
                let line = self.files.iter().find(|f| f.name == stop.file).map_or(0, |f| f.line(stop.offset));
                (Place { file: stop.file, line, message: String::new() }, stop.why)
            })?;
            if found.lost.gone.is_subset(&before.gone) {
                break found;
            }
            before.gone.extend(found.lost.gone);
        };
        (self.lost, self.cuts) = (Some(found.lost), found.cuts);
        for key in 0..self.entries.len() {
            let Entry { file, function, verdict, .. } = &self.entries[key];
            if (found.asides.contains(&(verdict.file.clone(), function.name_at)) || self.is_cut(*file, function.start)) && self.aside.insert(key) {
                let at = |offset| (verdict.file.clone(), offset);
                let mut named = found.words.range(at(function.start)..at(function.end)).next();
                if named.is_none() {
                    // It can also go with the impl or module that it is in.
                    let around = self.cuts(*file).iter().find(|(start, end)| *start <= function.start && function.start < *end);
                    named = around.and_then(|(start, end)| found.words.range(at(*start)..at(*end)).next());
                }
                let reason = match named {
                    Some(((_, offset), word)) if self.unlike.contains(word) => Reason::new(
                        self.files[*file].line(*offset),
                        format!("`{word}` could be another method in Rattle than in `rustc`, if this is a pointer to a `str`, a slice or a `dyn`"),
                    ),
                    Some(((_, offset), word)) => Reason::new(self.files[*file].line(*offset), format!("this needs `{word}`, which Rox left out")),
                    None => Reason::new(verdict.line, format!("this needs {names}, or something here that does")),
                };
                self.explain(key, reason);
            }
        }
        Ok(())
    }

    /// Leave out the items that Rattle refuses at these places, with what needs them. False if we can't, or if that is nothing new.
    fn leave_out_items(&mut self, places: Vec<(String, usize)>, stops: &[Place]) -> bool {
        if self.lays_out {
            let of_macros: BTreeSet<String> =
                places.iter().filter_map(|(file, offset)| macro_at(&self.files.iter().find(|f| f.name == *file)?.text, *offset)).collect();
            let start = self.of.clone();
            let laid_out = of_macros.iter().fold(start.clone(), |of, name| of.laid_out(name).unwrap_or(of));
            if !Arc::ptr_eq(&laid_out, &start) {
                self.laid_out = Some(laid_out);
                return false;
            }
        }
        let count = |cuts: &Cuts| cuts.iter().map(|(_, cuts)| cuts.iter().map(|(start, end)| end - start).sum::<usize>()).sum::<usize>();
        let (before, known) = (count(&self.cuts), self.unread.len());
        self.unread.extend(places);
        let done = self.leave_out("an item that Rattle can't read");
        if done.is_ok() && count(&self.cuts) > before {
            self.report.left_out.extend(stops.iter().cloned());
            for stop in stops {
                self.note(format!(
                    "Rattle can't read {} line {}: {}. Rox left that out with what needs it, and checked the rest.",
                    stop.file, stop.line, stop.message
                ));
            }
            return true;
        }
        self.unread.truncate(known);
        if let Err((place, why)) = done {
            self.note(explain::kept(stops, &why, &place.file, place.line));
        } else if let Some(stop) = stops.first() {
            self.note(format!("Rox found nothing that it may leave out at {} line {}.", stop.file, stop.line));
        }
        false
    }

    fn cuts(&self, file: usize) -> &[(usize, usize)] {
        get(&self.cuts, &self.files[file].name).map_or(&[], Vec::as_slice)
    }

    fn is_cut(&self, file: usize, offset: usize) -> bool {
        self.cuts(file).iter().any(|(start, end)| *start <= offset && offset < *end)
    }

    /// The crates that this one uses, and those that they use, without the ones that Rattle can't read.
    fn uses(&self) -> Vec<Arc<Check>> {
        let (mut found, mut waiting): (Vec<Arc<Check>>, Vec<&str>) = (vec![], self.present.iter().map(|(_, c)| c.name.as_str()).collect());
        while let Some(name) = waiting.pop() {
            if !found.iter().any(|c| c.of.name == name) {
                let each = &self.others[name];
                waiting.extend(each.present.iter().map(|(_, c)| c.name.as_str()));
                found.push(each.clone());
            }
        }
        found
    }

    /// The crate and the id of all that the crates that we use set aside themselves.
    fn others_aside(&self) -> Vec<(String, String)> {
        let of = |each: Arc<Check>| {
            let name = each.of.name.split(' ').next().unwrap_or_default().to_string();
            each.report.aside.iter().filter(|a| a.other.is_none()).map(|a| (name.clone(), a.id.clone())).collect::<Vec<_>>()
        };
        self.uses().into_iter().flat_map(of).collect()
    }

    /// Whether an answer here takes something to be safe that wasn't confirmed.
    fn supposes(&self) -> bool {
        !self.aside.is_empty() || !self.unshared.is_empty() || !self.others_aside().is_empty()
    }

    fn find_examples(&mut self) {
        if !self.of.uses.is_empty() {
            return self.note("Rox doesn't look for examples in a crate that uses others yet.");
        }
        if self.supposes() || self.entries.iter().any(|e| e.verdict.safe != "yes") {
            return self.note("Rox runs a crate to look for examples only if all of it is proved safe.");
        }
        let files: Vec<(String, Text)> = self.files.iter().map(|f| (f.name.clone(), f.plain.clone())).collect();
        // To run a function on values that it doesn't allow would be undefined behavior.
        let any_values = |e: &Entry| !e.rules.iter().any(|r| r.kind == Kind::Requires);
        let may = self.entries.iter().enumerate().filter(|(_, e)| e.verdict.panics == "may" && any_values(e));
        let wanted: Vec<_> = may.map(|(key, e)| (key, e.verdict.file.as_str(), &e.function)).collect();
        let (found, note) = examples::find(&self.of, &files, &wanted);
        for (key, example) in found {
            self.entries[key].verdict.example = Some(example);
        }
        let open = |(key, e): (usize, &Entry)| (0..e.rules.len()).filter(|&i| e.verdict.rules[i].proved == "no").map(|i| (key, i)).collect::<Vec<_>>();
        let open: Vec<(usize, usize)> = self.entries.iter().enumerate().filter(|(_, e)| any_values(e)).flat_map(open).collect();
        let test = |(at, &(key, i)): (usize, &(usize, usize))| {
            let entry = &self.entries[key];
            (at, entry.verdict.file.as_str(), &entry.function, entry.rules[i].test.as_str())
        };
        let wanted: Vec<_> = open.iter().enumerate().map(test).filter(|(.., test)| !test.is_empty()).collect();
        if !wanted.is_empty() {
            for (at, tested) in examples::test_rules(&self.of, &files, &wanted).0 {
                self.entries[open[at].0].verdict.rules[open[at].1].tested = Some(tested);
            }
        }
        if !note.is_empty() {
            self.note(note);
        }
    }

    /// Ask each function that has to be free of panics to end too, and take back what isn't proved.
    fn find_ending(&mut self, build: &Build) -> Result<(), Unavailable> {
        let may_ask = |e: &Entry| e.verdict.panics == "never" && !e.rules.iter().any(|r| r.kind == Kind::Panics);
        self.ending = (0..self.entries.len()).filter(|&key| may_ask(&self.entries[key])).collect();
        let asked = self.ending.clone();
        self.entries.iter_mut().for_each(|e| e.verdict.ends = "unknown");
        while !self.ending.is_empty() {
            let before = self.ending.len();
            let result = self.build_marked(build)?;
            if result.proved {
                break;
            }
            for problem in &result.problems {
                self.learn_ending(problem);
            }
            if before == self.ending.len() {
                self.note("Rox couldn't find out which functions end.");
                return Ok(());
            }
        }
        for key in asked {
            let ends = if self.ending.contains(&key) { "yes" } else { "no" };
            let Entry { rules, verdict, .. } = &mut self.entries[key];
            verdict.ends = ends;
            for (_, shown) in rules.iter().zip(&mut verdict.rules).filter(|(rule, _)| rule.kind == Kind::Decreases) {
                shown.proved = ends;
            }
        }
        Ok(())
    }

    fn learn_ending(&mut self, problem: &Problem) {
        if problem.file == PROOF {
            for key in self.for_line(problem.line) {
                self.not_ending(key, self.entries[key].verdict.line, &explain::refusal(&problem.message));
            }
        } else if let Some((_, _, Some(key))) = self.place(problem) {
            for goal in &problem.goals {
                self.not_ending(key, goal.line, &explain::ending(goal, &|name| self.callee(name)));
            }
            if problem.goals.is_empty() {
                let why = if problem.message.contains("recursive") { "it may call itself without end" } else { &problem.message };
                self.not_ending(key, problem.line, why);
            }
        }
    }

    /// The functions that a line of the proof file is for, or all of them if it is for none.
    fn for_line(&self, line: usize) -> BTreeSet<usize> {
        match self.invariant_lines.get(&line) {
            Some(&key) => [key].into(),
            None => self.invariant_lines.values().copied().collect(),
        }
    }

    /// The file, the offset and the function of a problem in a marked copy.
    fn place(&self, problem: &Problem) -> Option<(usize, usize, Option<usize>)> {
        let (file, copy) = get(&self.copies, &problem.file)?;
        let offset = copy.original(problem.line, problem.column);
        Some((*file, offset, self.owner(*file, offset)))
    }

    /// The innermost function around an offset.
    fn owner(&self, file: usize, offset: usize) -> Option<usize> {
        self.files[file].owner(offset).map(|i| self.firsts[file] + i)
    }

    fn not_ending(&mut self, key: usize, line: usize, why: &str) {
        self.ending.remove(&key);
        self.explain(key, Reason::new(line, format!("may not end: {why}")));
    }

    /// The measure of each loop of a function that has to end, or None if a loop has none.
    fn measures(&mut self, key: usize) -> Option<Vec<(String, String)>> {
        let Entry { file, function, rules, .. } = &self.entries[key];
        let (file, mut found) = (&self.files[*file], vec![]);
        for each in loops(&file.text, function).into_iter().filter(|l| l.kind != "for") {
            let given = rules.iter().find(|r| r.kind == Kind::Decreases && r.of_loop == each.name).map(|r| r.clause.clone());
            let given = given.or_else(|| rules::likely_measure(&each, &file.text, function, &self.fields));
            let Some(given) = given.filter(|_| !each.name.is_empty()) else {
                let label = if each.name.is_empty() { ", and give it a label" } else { "" };
                let line = file.line(each.start);
                self.not_ending(key, line, &format!("say what falls on each turn of this loop, as in `//@ decreases high - low`{label}"));
                return None;
            };
            put(&mut found, &each.name, given);
        }
        Some(found)
    }

    fn taken_back(&self) -> usize {
        self.open.len() + self.dropped.len() + self.partial.len() + self.unmarked.len() + self.plain.len()
    }

    fn build(&mut self, build: &Build, which: &[usize]) -> Result<Verdicts, Unavailable> {
        self.report.builds += 1;
        // The copies that we need come last, since we keep where their lines are from.
        let guesses = self.guesses();
        let mut asked = BTreeMap::new();
        for &which in which {
            let package = self.whole_package(which);
            self.built.insert(self.names[which].clone(), package.clone());
            asked.insert(self.names[which].clone(), package);
        }
        let mut found = Verdicts::new();
        for (name, package) in &asked {
            found.extend(self.guessed.iter().find(|(guess, _)| guess == package).map(|(_, verdict)| (name.clone(), verdict.clone())));
        }
        asked.retain(|name, _| !found.contains_key(name));
        // While the plain copy fails, nobody reads the answer about the marked one.
        if asked.is_empty() || found.get(&self.names[PLAIN]).is_some_and(|plain| !plain.proved) {
            return Ok(found);
        }
        let mut extra: Vec<Arc<Package>> = vec![];
        for guess in guesses {
            if !asked.values().chain(&extra).chain(self.guessed.iter().map(|(known, _)| known)).any(|known| *known == guess) {
                asked.insert(format!("{}{GUESS}{}", self.names[MARKED], extra.len()), guess.clone());
                extra.push(guess);
            }
        }
        for (name, verdict) in build(&asked)? {
            if name.contains(GUESS) {
                if verdict.failed.is_none() {
                    self.guessed.push((asked[&name].clone(), verdict));
                }
            } else if let Some(why) = verdict.failed {
                return Err(Unavailable(explain::failure(why, minutes())));
            } else {
                found.insert(name, verdict);
            }
        }
        Ok(found)
    }

    fn whole_package(&mut self, which: usize) -> Arc<Package> {
        let mut package = if which == MARKED { self.marked_package() } else { self.plain_package() };
        let offers = self.present.iter().filter_map(|(name, each)| Some((name.clone(), self.others[&each.name].proved.clone()?)));
        let offers: Vec<Offer> = offers.collect();
        let chosen = if which == MARKED { agreeing(&offers) } else { offers.iter().map(|(_, both)| both[PLAIN].clone()).collect() };
        package.uses.extend(offers.iter().map(|(name, _)| name.clone()).zip(chosen));
        package.called = self.of.library.clone();
        for (name, each) in &self.present {
            if *name != each.library && !each.library.is_empty() {
                call_it(name, &each.library, &mut package);
            }
        }
        Arc::new(package)
    }

    /// The copies that the next rounds may ask about.
    fn guesses(&mut self) -> Vec<Arc<Package>> {
        if self.past.is_none() || !self.ending.is_empty() {
            return vec![];
        }
        let (taken, round) = (self.taken(), self.rounds.len());
        let news = self.rounds.last().map(|before| taken.since(before)).unwrap_or_default();
        self.rounds.push(taken.clone());
        let mut plans: Vec<Vec<Taken>> = vec![];
        if self.expected.len() > round {
            plans.push(self.expected[round..].to_vec());
        }
        // When this check isn't going as the last one did, the code itself says who is next.
        if round > 0 && self.expected.get(round - 1) != Some(&news) || plans.is_empty() {
            plans.extend([false, true].map(|any| self.callers_next(&news, any)));
        }
        let now = (self.open.clone(), self.dropped.clone(), self.aside.clone(), self.unmarked.clone(), self.unshared.clone());
        let of_types = (self.partial.clone(), self.plain.clone(), self.each_type, self.const_eval, self.guided);
        let of_plain = |more: &Taken| !(more.aside.is_empty() && more.unshared.is_empty()) || more.const_eval || more.guided;
        let mut found: Vec<Arc<Package>> = vec![];
        for plan in plans {
            let mut taken = taken.clone();
            for (i, more) in plan.iter().enumerate() {
                taken.add(more);
                self.suppose(&taken);
                let plain = of_plain(more).then_some(PLAIN);
                let marked = (!plan.get(i + 1).is_some_and(of_plain)).then_some(MARKED);
                for which in plain.into_iter().chain(marked) {
                    let guess = self.whole_package(which);
                    if found.len() < AHEAD && !found.contains(&guess) {
                        found.push(guess);
                    }
                }
            }
        }
        (self.open, self.dropped, self.aside, self.unmarked, self.unshared) = now;
        (self.partial, self.plain, self.each_type, self.const_eval, self.guided) = of_types;
        found
    }

    /// What the next rounds take back if each function that calls one that has just lost its promise loses its own.
    /// `any` also counts a call of a method by its name alone, since we don't know the type of what it is called on.
    fn callers_next(&self, news: &Taken, any: bool) -> Vec<Taken> {
        let id = |e: &Entry| -> Id { (e.verdict.file.clone(), e.verdict.id.clone()) };
        let mut lost: Vec<&Function> = self.entries.iter().filter(|e| news.open.contains(&id(e))).map(|e| &e.function).collect();
        let mut left: Vec<usize> =
            (0..self.entries.len()).filter(|key| !self.open.contains(key) && !self.unmarked.contains(key) && !self.is_aside(*key)).collect();
        let calls: BTreeMap<usize, Vec<Call>> = if lost.is_empty() {
            return vec![];
        } else {
            left.iter().map(|&key| (key, foresight::calls(&self.files[self.entries[key].file].text, &self.entries[key].function))).collect()
        };
        let mut plan = vec![];
        while !lost.is_empty() && plan.len() < AHEAD {
            let (next, rest): (Vec<usize>, Vec<usize>) = left.iter().partition(|key| calls[key].iter().any(|call| lost.iter().any(|f| call.may_be(f, any))));
            let mut more = Taken::default();
            for &key in &next {
                let rules = &self.entries[key].rules;
                more.open.insert(id(&self.entries[key]));
                more.dropped.extend(rules.iter().enumerate().filter(|(_, r)| r.kind == Kind::Panics).map(|(i, _)| (id(&self.entries[key]), i)));
            }
            if !next.is_empty() {
                plan.push(more);
            }
            lost = next.iter().map(|&key| &self.entries[key].function).collect();
            left = rest;
        }
        plan
    }

    /// What we have taken back so far, in words that outlast an edit.
    fn taken(&self) -> Taken {
        let id = |key: &usize| -> Id { (self.entries[*key].verdict.file.clone(), self.entries[*key].verdict.id.clone()) };
        let name = |file: usize| self.files[file].name.clone();
        let nth = |(file, at): &(usize, usize)| self.files[*file].types.iter().position(|(start, _)| start == at).map(|i| (name(*file), i));
        Taken {
            open: self.open.iter().map(id).collect(),
            dropped: self.dropped.iter().map(|(key, i)| (id(key), *i)).collect(),
            aside: self.aside.iter().map(id).collect(),
            unmarked: self.unmarked.iter().map(id).collect(),
            unshared: self.unshared.iter().map(|((file, ..), words)| (name(*file), words.clone())).collect(),
            partial: self.partial.iter().filter_map(nth).collect(),
            plain: self.plain.iter().map(|&file| name(file)).collect(),
            guided: self.guided,
            each_type: self.each_type,
            const_eval: self.const_eval,
        }
    }

    /// Take back exactly that, as far as this text still has it.
    fn suppose(&mut self, taken: &Taken) {
        let keys: BTreeMap<Id, usize> = self.entries.iter().enumerate().map(|(key, e)| ((e.verdict.file.clone(), e.verdict.id.clone()), key)).collect();
        let files: BTreeMap<&str, usize> = self.files.iter().enumerate().map(|(i, file)| (file.name.as_str(), i)).collect();
        let known = |ids: &BTreeSet<Id>| ids.iter().filter_map(|id| keys.get(id).copied()).collect::<BTreeSet<usize>>();
        let type_at = |(name, i): &(String, usize)| files.get(name.as_str()).and_then(|&file| Some((file, self.files[file].types.get(*i)?.0)));
        let of_threads = |(name, words): &(String, String)| {
            let &file = files.get(name.as_str())?;
            let (start, end, words) = thread_impls(&self.files[file].plain).into_iter().find(|(_, _, there)| there == words)?;
            Some(((file, start, end), words))
        };
        let dropped = taken.dropped.iter().filter_map(|(id, i)| keys.get(id).filter(|&&key| *i < self.entries[key].rules.len()).map(|&key| (key, *i)));
        let sets = (known(&taken.open), dropped.collect(), known(&taken.aside), known(&taken.unmarked), taken.unshared.iter().filter_map(of_threads).collect());
        let of_types = (taken.partial.iter().filter_map(type_at).collect(), taken.plain.iter().filter_map(|name| files.get(name.as_str()).copied()).collect());
        (self.open, self.dropped, self.aside, self.unmarked, self.unshared) = sets;
        (self.partial, self.plain) = of_types;
        (self.each_type, self.const_eval, self.guided) = (taken.each_type, taken.const_eval, taken.guided);
    }

    fn keep_rounds(&self) {
        let Some(folder) = &self.past else { return };
        let steps: Vec<Taken> = self.rounds.windows(2).map(|pair| pair[1].since(&pair[0])).collect();
        if steps != self.expected {
            let key = self.names[PLAIN].trim_end_matches("_safe");
            foresight::save(&folder.join(format!("rounds-{key}.json")), &steps);
        }
    }

    fn build_marked(&mut self, build: &Build) -> Result<crate::rattle::Verdict, Unavailable> {
        let mut results = self.build(build, &[MARKED])?;
        results.remove(&self.names[MARKED]).ok_or_else(|| Unavailable("The prover gave no verdict.".to_string()))
    }

    /// Whether a function, or one that it is inside, is set aside.
    fn is_aside(&self, key: usize) -> bool {
        let Entry { file, function, .. } = &self.entries[key];
        let around = |e: &Entry| e.file == *file && e.function.start <= function.start && function.end <= e.function.end;
        self.aside.iter().any(|&other| around(&self.entries[other]))
    }

    /// The text with the body of each function that is set aside left empty, and what goes in its place.
    ///
    /// A body that never returns fits any type, and promises its callers nothing. So what is proved about them
    /// holds for the real body too, if that is safe.
    fn without_aside(&self, file: usize, text: &[char]) -> (Text, Vec<(usize, String)>) {
        let (mut made, mut marks) = (text.to_vec(), vec![]);
        let own: Vec<&Function> = self.aside.iter().map(|&key| &self.entries[key]).filter(|e| e.file == file).map(|e| &e.function).collect();
        for function in &own {
            if !self.is_cut(file, function.start) && !own.iter().any(|f| f.start < function.start && function.end <= f.end) {
                blank(&mut made, function.body + 1..function.end - 1);
                marks.push((function.body + 1, " loop {} ".to_string()));
            }
        }
        for ((of, start, end), _) in &self.unshared {
            if *of == file {
                blank(&mut made, *start..*end);
            }
        }
        for (start, end) in self.cuts(file) {
            blank(&mut made, *start..*end);
        }
        marks.extend(foreign(&made));
        (made, marks)
    }

    fn plain_copy(&self, file: usize) -> Copy {
        let (made, marks) = {
            let (plain, features) = (&self.files[file].plain, &self.of.features);
            let has_set = features.iter().any(|f| f.starts_with(SET));
            let kept = if has_set || self.settled.contains(&file) || asks_env(&tokens(plain)).is_some() {
                settled(plain, features, self.of.wrappers())
            } else {
                without_off_modules(plain, features, self.of.wrappers())
            };
            self.without_aside(file, &unwrapped(&kept, self.of.hands_on()))
        };
        Copy::new(&made, marks)
    }

    fn package(&self, root: &str, files: BTreeMap<String, String>, invariants: String) -> Package {
        // Rattle has no other `cfg`, so those of a build script are settled in the copy.
        let features = self.of.features.iter().filter(|f| !f.starts_with(SET)).cloned().collect();
        let edition = self.of.edition.clone();
        let by_element = invariants.contains(ELEMENT) || files.values().any(|text| text.contains(&format!("use {ELEMENT} }}")));
        Package {
            root: root.to_string(),
            files,
            edition,
            features,
            invariants,
            const_eval: self.const_eval,
            by_element,
            quick: self.quick,
            ..Package::default()
        }
    }

    fn plain_package(&mut self) -> Package {
        if self.guided {
            let (package, copies) = self.ruled_package(false);
            self.plain_copies = copies;
            return package;
        }
        let copies: Vec<Copy> = (0..self.files.len()).map(|file| self.plain_copy(file)).collect();
        let files = self.files.iter().zip(&copies).map(|(file, copy)| (file.name.clone(), string(&copy.text))).collect();
        let path = |file: &File| format!("src/{}", file.name.strip_prefix("../").unwrap_or(&file.name));
        self.plain_copies = copies.into_iter().enumerate().map(|(i, copy)| (path(&self.files[i]), (i, copy))).collect();
        self.package(&self.of.root, files, String::new())
    }

    /// Whether a function has a rule of one of these kinds that still stands.
    fn has_rule(&self, kinds: &[Kind]) -> bool {
        (0..self.files.len()).any(|file| self.file_has_rule(file, kinds))
    }

    fn file_has_rule(&self, file: usize, kinds: &[Kind]) -> bool {
        let stands = |key: usize| self.entries[key].rules.iter().enumerate().any(|(i, r)| kinds.contains(&r.kind) && !self.dropped.contains(&(key, i)));
        !self.plain.contains(&file) && (0..self.entries.len()).any(|key| self.entries[key].file == file && stands(key))
    }

    /// Set aside each function with a problem in its body. If there is none, say what stopped us, and return false.
    fn set_aside(&mut self, problems: &[Problem]) -> bool {
        let known = |check: &Check| check.aside.len() + check.unshared.len() + check.settled.len() + check.dropped.len() + check.plain.len();
        let (before, mut stops, mut places) = (known(self), vec![], vec![]);
        for problem in problems {
            let found = get(&self.plain_copies, &problem.file).map(|(file, copy)| (*file, copy.original(problem.line, problem.column)));
            let (file, offset) = (found.map(|(file, _)| file), found.map_or(0, |(_, offset)| offset));
            let name = file.map_or(problem.file.clone(), |file| self.files[file].name.clone());
            if self.guided && self.learn_rules(problem, found) {
                continue;
            }
            if let Some(file) = file.filter(|&file| self.is_off(file, offset)) {
                if self.settled.insert(file) {
                    self.note(format!("A `cfg` turns off {name} line {}, which Rattle can't read. Rox left out what is off in that file.", problem.line));
                }
                continue;
            }
            let owner = file.and_then(|file| self.owner(file, offset).or_else(|| self.named(file, offset, problem)));
            // What a body borrows can also be reported at the type that it returns.
            let is_of_body = |key: usize| offset > self.entries[key].function.body || OF_A_BODY.contains(&&*problem.message) && !self.aside.contains(&key);
            if let Some(key) = owner.filter(|&key| !problem.goals.is_empty() || is_of_body(key)) {
                self.aside.insert(key);
                if problem.goals.is_empty() {
                    self.explain(key, Reason::new(problem.line, explain::unread(&problem.message)));
                } else {
                    self.entries[key].verdict.safe = "no";
                }
                for goal in &problem.goals {
                    let message = explain::safety(goal, &|name| self.ruled(name, Kind::Requires));
                    self.explain(key, Reason { line: goal.line, message, goal: goal.text.clone() });
                }
            } else if !file
                .is_some_and(|file| self.set_macro_aside(file, offset, problem) || self.set_callers_aside(file, offset, problem) || self.unshare(file, offset))
            {
                let stop = Place { file: name.clone(), line: problem.line, message: problem.message.clone() };
                if file.is_some() && problem.message.starts_with(OVERRIDE) {
                    self.overrides.insert((name.clone(), offset));
                }
                places.extend(file.map(|_| (name, offset)));
                if !stops.contains(&stop) {
                    stops.push(stop);
                }
            }
        }
        if known(self) > before || places.len() >= stops.len() && !places.is_empty() && self.leave_out_items(places, &stops) {
            return true;
        }
        if self.of.script && self.of.out.is_none() && stops.iter().any(|stop| stop.message.contains("`include`")) {
            self.note("Its build script may write a file that this includes. With `--build-scripts`, Rox has Cargo run it first.");
        }
        self.report.refused.extend(stops);
        self.note("Rattle gives no verdict on this crate, so nothing else in it is confirmed.");
        false
    }

    /// Take back the rules that this problem is about, once the plain copy has them. False if it is about something else, or about more than rules.
    fn learn_rules(&mut self, problem: &Problem, found: Option<(usize, usize)>) -> bool {
        if problem.file == PROOF {
            for key in self.for_line(problem.line) {
                self.drop_rules(key, &[Kind::Invariant], Some(&explain::refusal(&problem.message)));
            }
            return true;
        }
        let Some((file, offset)) = found else { return false };
        let owner = self.owner(file, offset);
        if problem.goals.is_empty() {
            if !self.file_has_rule(file, &OF_SAFETY) {
                return false;
            }
            match owner.filter(|&key| offset <= self.entries[key].function.body && self.keeps_rules(key)) {
                Some(key) => self.drop_rules(key, &Kind::ALL, Some(&explain::refusal(&problem.message))),
                // The file went without rules before, so it can go so again.
                None => self.no_marks(file, problem),
            }
            return true;
        }
        let Some(key) = owner else { return false };
        let of_rule = |goal: &&Goal| explain::of_invariant(goal).is_some() || explain::of_ensures(goal);
        let (rules, others): (Vec<&Goal>, Vec<&Goal>) = problem.goals.iter().partition(of_rule);
        for goal in rules {
            self.break_rule(key, goal);
        }
        others.is_empty()
    }

    fn keeps_rules(&self, key: usize) -> bool {
        (0..self.entries[key].rules.len()).any(|i| !self.dropped.contains(&(key, i)))
    }

    /// Whether a `cfg` turns off what is at this place, and the copy still had it.
    fn is_off(&self, file: usize, offset: usize) -> bool {
        let File { plain, text, .. } = &self.files[file];
        !self.settled.contains(&file) && offset < text.len() && text[offset].is_whitespace() && !plain[offset].is_whitespace()
    }

    /// The function that a problem names, if it is one of those that the call here gets: `f! { fn a() { .. } fn b() { .. } }`.
    /// Rattle gives such a problem the place of the whole call.
    fn named(&self, file: usize, offset: usize, problem: &Problem) -> Option<usize> {
        let name = re!(r"^`([\w-]+)` has goals ").captures(&problem.message).filter(|_| !problem.goals.is_empty())?[1].to_string();
        let plain = &self.files[file].plain;
        let of = called(plain, offset)?;
        let is_it = |entry: &Entry| {
            let own = entry.function.last();
            entry.file == file && (name == own || name.ends_with(&format!("-{own}"))) && called(plain, entry.function.start).as_ref() == Some(&of)
        };
        let mut all = (0..self.entries.len()).filter(|&key| is_it(&self.entries[key]));
        // If it is aside already, the problem is with more than its body.
        all.next().filter(|key| all.next().is_none() && !self.is_aside(*key))
    }

    /// Set aside the functions that a macro of this crate wrote where the problem is. False if that sets nothing new aside.
    fn set_macro_aside(&mut self, user: usize, offset: usize, problem: &Problem) -> bool {
        let before = self.aside.len();
        let Some(name) = called(&self.files[user].plain, offset) else { return false };
        let of_file = |(i, file): (usize, &File)| get(&macros(&file.plain), &name).into_iter().flatten().map(|f| (i, f.clone())).collect::<Vec<_>>();
        let mut found: Vec<(usize, Function)> = self.files.iter().enumerate().flat_map(of_file).collect();
        let first = re!(r"^`[^`]*?(\w+)` ").captures(&problem.message).filter(|_| !problem.goals.is_empty());
        if let Some(first) = first.filter(|first| found.iter().any(|(_, f)| f.last() == &first[1])) {
            found.retain(|(_, f)| f.last() == &first[1]);
        }
        for (file, function) in found {
            let key = self.entries.iter().position(|e| e.file == file && e.function == function).unwrap_or_else(|| {
                let shown = format!("{name}!::{}", function.last());
                let of = &self.files[file];
                let same = self.entries.iter().filter(|e| e.file == file && e.verdict.id.split('#').next() == Some(&shown)).count();
                let id = if same > 0 { format!("{shown}#{}", same + 1) } else { shown.clone() };
                let verdict = unknown(of, &function, shown, id);
                self.entries.push(Entry { file, function, rules: vec![], verdict });
                self.entries.len() - 1
            });
            self.aside.insert(key);
            let message = match problem.goals.first() {
                Some(goal) => {
                    self.entries[key].verdict.safe = "no";
                    explain::safety(goal, &|name| self.ruled(name, Kind::Requires))
                }
                None => explain::unread(&problem.message),
            };
            let place = format!("{message}, where {} line {} uses `{name}!`", self.files[user].name, problem.line);
            self.explain(key, Reason::new(self.entries[key].verdict.line, place));
        }
        self.aside.len() > before
    }

    /// Set aside the functions that call a macro of this crate, if the problem is inside that macro. Nothing reads a macro that isn't called.
    /// False if that sets nothing new aside, or if a call isn't in a function.
    fn set_callers_aside(&mut self, at: usize, offset: usize, problem: &Problem) -> bool {
        let Some(name) = macro_around(&self.files[at].plain, offset) else { return false };
        let (mut names, mut callers) = (vec![name], BTreeSet::new());
        let mut next = 0;
        while let Some(name) = names.get(next).cloned() {
            for file in 0..self.files.len() {
                for call in calls(&self.files[file].plain, &name) {
                    if self.is_cut(file, call) {
                        continue;
                    }
                    if let Some(key) = self.owner(file, call).filter(|&key| call > self.entries[key].function.body) {
                        callers.insert(key);
                    } else if let Some(other) = macro_around(&self.files[file].plain, call) {
                        if !names.contains(&other) {
                            names.push(other);
                        }
                    } else {
                        return false;
                    }
                }
            }
            next += 1;
        }
        let before = self.aside.len();
        let place = format!("{}, in `{}!` at {} line {}", explain::unread(&problem.message), names[0], self.files[at].name, problem.line);
        for key in callers {
            if self.aside.insert(key) {
                self.explain(key, Reason::new(self.entries[key].verdict.line, place.clone()));
            }
        }
        self.aside.len() > before
    }

    /// Leave out an `unsafe impl` of `Send` or `Sync`. It has no code, and code that needs it no longer builds without it.
    fn unshare(&mut self, file: usize, offset: usize) -> bool {
        let found = thread_impls(&self.files[file].plain).into_iter().find(|(start, end, _)| *start <= offset && offset < *end);
        let Some((start, end, words)) = found else { return false };
        let place = (file, start, end);
        if !self.unshared.iter().any(|(there, _)| *there == place) {
            self.unshared.push((place, words));
        }
        true
    }

    fn marked_package(&mut self) -> Package {
        self.built_each_type = self.each_type;
        self.built_partial = self.partial.clone();
        let (package, copies) = self.ruled_package(true);
        self.copies = copies;
        package
    }

    /// A copy with the rules in it. If it is `calm`, each function also has to be free of panics. If not, only files with rules differ from the plain copy.
    fn ruled_package(&mut self, calm: bool) -> (Package, Copies) {
        let (mut files, mut given, mut copies) = (BTreeMap::new(), vec![], vec![]);
        let is_plain: Vec<bool> = (0..self.files.len()).map(|file| self.plain.contains(&file) || !calm && !self.file_has_rule(file, &OF_SAFETY)).collect();
        for (file, &plain) in is_plain.iter().enumerate() {
            let name = self.files[file].name.clone();
            if plain {
                let place = match self.of.places.iter().find(|(of, _)| *of == name) {
                    Some((_, place)) => place.replace(".rt", ".rs"),
                    None => name,
                };
                let mut copy = self.plain_copy(file);
                copy.text = without_paths(&copy.text);
                files.insert(place.clone(), string(&copy.text));
                if !calm {
                    copies.push((format!("src/{place}"), (file, copy)));
                }
                continue;
            }
            let (made, mut marks) = self.without_aside(file, &self.files[file].text);
            let derives = if self.each_type || !calm { "" } else { DERIVES };
            marks.push((0, if name == self.of.root { format!("{ROOT}{derives}{DIALECT}") } else { DIALECT.to_string() }));
            // The crate's mark is taken back from a type, and a type's own is left out.
            let word = if self.each_type { "#[never_panics] " } else { "#[partial] " };
            for &(at, _) in &self.files[file].types {
                if calm && !self.is_cut(file, at) && self.partial.contains(&(file, at)) != self.each_type {
                    marks.push((at, word.to_string()));
                }
            }
            for i in 0..self.files[file].functions.len() {
                let key = self.firsts[file] + i;
                if !self.is_aside(key) {
                    self.mark(key, calm, &mut marks, &mut given);
                } else if self.is_outermost_aside(key) && !self.is_cut(file, self.entries[key].function.start) {
                    // Its callers still have to meet what it asks of them.
                    marks.extend(self.required(key));
                }
            }
            if marks.iter().any(|(_, words)| words.contains(ELEMENT)) {
                marks.push((made.len(), format!("\nghost {{ from native.List use {ELEMENT} }};\n")));
            }
            let (target, copy) = (self.of.marked_name(&name), Copy::new(&without_paths(&made), marks));
            files.insert(target.clone(), string(&copy.text));
            copies.push((format!("src/{target}"), (file, copy)));
        }
        let root_is_plain = is_plain.iter().zip(&self.files).any(|(&plain, file)| plain && file.name == self.of.root);
        let invariants = self.invariants(&given);
        (self.package(if root_is_plain { &self.of.root } else { "lib.rt" }, files, invariants), copies)
    }

    /// Whether a function is set aside itself, and not only one around it.
    fn is_outermost_aside(&self, key: usize) -> bool {
        let Entry { file, function, .. } = &self.entries[key];
        let around = |e: &Entry| e.file == *file && e.function.start < function.start && function.end <= e.function.end;
        self.aside.contains(&key) && !self.aside.iter().any(|&other| around(&self.entries[other]))
    }

    /// What a function asks of its callers, and where that goes.
    fn required(&self, key: usize) -> Option<(usize, String)> {
        let Entry { function, rules, .. } = &self.entries[key];
        let kept = rules.iter().enumerate().filter(|(i, r)| r.kind == Kind::Requires && !self.dropped.contains(&(key, *i)));
        let clauses: String = kept.map(|(_, r)| format!("requires {{ {} }} ", r.clause)).collect();
        Some((function.body, clauses)).filter(|(_, clauses)| !clauses.is_empty())
    }

    /// Mark one function with what it still promises.
    fn mark(&mut self, key: usize, calm: bool, marks: &mut Vec<(usize, String)>, given: &mut Vec<Given>) {
        let measures = if self.ending.contains(&key) { self.measures(key) } else { None };
        let Entry { file, function, rules, .. } = &self.entries[key];
        let kept: Vec<&Rule> = rules.iter().enumerate().filter(|(i, _)| !self.dropped.contains(&(key, *i))).map(|(_, r)| r).collect();
        let of = |kind: Kind| kept.iter().filter(move |r| r.kind == kind);
        let mut clauses: Vec<String> = self.required(key).into_iter().map(|(_, clauses)| clauses).collect();
        if calm && !self.open.contains(&key) && !self.unmarked.contains(&key) {
            let limits: Vec<&str> = of(Kind::Panics).map(|r| r.clause.as_str()).collect();
            if limits.is_empty() {
                marks.push((function.start, if self.ending.contains(&key) { "#[total] " } else { "#[never_panics] " }.to_string()));
            } else {
                clauses.push(format!("panics_only_if {{ {} }} ", limits.join(" ⊎ ")));
            }
        }
        clauses.extend(of(Kind::Ensures).map(|r| format!("ensures {{ {} }} ", r.clause)));
        if !clauses.is_empty() {
            marks.push((function.body, clauses.concat()));
        }
        let invariants: Vec<(String, String)> = of(Kind::Invariant).map(|r| (r.of_loop.clone(), r.clause.clone())).collect();
        let measures = measures.unwrap_or_default();
        if !invariants.is_empty() || !measures.is_empty() {
            given.push(Given { of: key, name: self.module(*file) + &function.rattle, invariants, measures });
        }
    }

    /// The proof file that hands Rattle each loop's invariant. We keep which function each line is for.
    fn invariants(&mut self, given: &[Given]) -> String {
        self.invariant_lines.clear();
        if given.is_empty() {
            return String::new();
        }
        let names: Vec<String> = given.iter().map(|g| format!("{}-given", g.name)).collect();
        let mut made = INVARIANTS.replace("GIVEN", &names.join(", "));
        if given.iter().flat_map(|g| &g.invariants).any(|(_, clause)| clause.contains("-each")) {
            made += "from RattleGenerated.Prelude use ℕ\n";
        }
        if given.iter().flat_map(|g| &g.invariants).any(|(_, clause)| clause.contains(ELEMENT)) {
            made += &format!("from native.List use {ELEMENT}\n");
        }
        for Given { of, name, invariants, measures } in given {
            let Entry { file, function, .. } = &self.entries[*of];
            // Rattle wants each loop named. One without an invariant gets one that says nothing.
            let mut fields = vec![];
            let mut seen = vec![];
            for each in loops(&self.files[*file].text, function).into_iter().filter(|l| !l.name.is_empty()) {
                if !seen.contains(&each.name) {
                    let clauses: Vec<&str> = invariants.iter().filter(|(of, _)| *of == each.name).map(|(_, clause)| clause.as_str()).collect();
                    let says = if clauses.is_empty() { "⊤".to_string() } else { clauses.join(" × ") };
                    fields.push(format!("{} = λ now. {says};", each.name));
                    seen.push(each.name);
                }
            }
            fields.extend(measures.iter().map(|(of, measure)| format!("{of}-measure = λ now. {measure};")));
            made += &format!("\nabbrev pub {name} {{𝓁}} : {name}-given {{𝓁, _}}\n{name} = record {{ {} }}\n", fields.join(" "));
            let last = made.matches('\n').count();
            self.invariant_lines.extend([(last - 1, *of), (last, *of)]);
        }
        made
    }

    /// The author's name for a function that Rattle names, if it is one of theirs.
    fn callee(&self, rattle_name: &str) -> Option<String> {
        let is_it = |e: &&Entry| !e.function.rattle.is_empty() && self.module(e.file) + &e.function.rattle == rattle_name;
        if let Some(entry) = self.entries.iter().rev().find(is_it) {
            return Some(entry.function.name.clone());
        }
        let words: Vec<&str> = rattle_name.split('-').collect();
        let end = *words.last()?;
        // Many types have a method of that name, so its type or its trait has to be there too.
        let fits = |f: &Function| f.last() == end && f.name.rsplit_once("::").map_or(!words.contains(&"impl"), |(of, _)| words.contains(&last(of)));
        let named = |check: &Check| check.entries.iter().filter(|e| fits(&e.function)).map(|e| e.function.name.clone()).collect::<Vec<_>>();
        let same = named(self);
        if same.len() == 1 && rattle_name.contains("-for-") {
            return same.into_iter().next();
        }
        let others: Vec<String> = self.uses().iter().flat_map(|each| named(each)).collect();
        let is_only = same.is_empty() && others.len() == 1;
        let dropped = re!(r"-impl-Drop-for-(\w+)-drop$").captures(rattle_name).map(|found| format!("{}::drop", &found[1]));
        others.into_iter().next().filter(|_| is_only).or(dropped)
    }

    /// The one function of that last name with rules of this kind, and those rules.
    fn ruled(&self, name: &str, kind: Kind) -> Option<(String, String)> {
        let of = |check: &Check| {
            let own = check.entries.iter().filter(|e| last(&e.function.name) == name);
            let rules = |e: &Entry| e.rules.iter().filter(|r| r.kind == kind).map(|r| r.text.as_str()).collect::<Vec<_>>().join(" and ");
            own.map(|e| (e.function.name.clone(), rules(e))).filter(|(_, rules)| !rules.is_empty()).collect::<Vec<_>>()
        };
        let mut found = of(self);
        found.extend(self.uses().iter().flat_map(|each| of(each)));
        if found.len() == 1 { found.pop() } else { None }
    }

    /// Take back what this problem shows to be too much. Returns a message if we can't.
    fn learn(&mut self, problem: &Problem) -> Option<String> {
        if problem.file == PROOF {
            let known = self.invariant_lines.contains_key(&problem.line);
            let keys = self.for_line(problem.line);
            for &key in &keys {
                let why = if known { explain::refusal(&problem.message) } else { problem.message.clone() };
                self.drop_rules(key, &[Kind::Invariant], Some(&why));
            }
            return if keys.is_empty() { Some(problem.message.clone()) } else { None };
        }
        let Some((file, offset, owner)) = self.place(problem) else {
            return Some(format!("{} ({}, line {})", problem.message, problem.file, problem.line));
        };
        let stuck = Some(format!("{} ({}, line {})", problem.message, self.files[file].name, problem.line));
        if problem.goals.is_empty() {
            self.learn_refusal(problem, file, offset, owner);
            return None;
        }
        let Some(key) = owner else {
            return if self.exempt(file, offset) || self.mark_each_type() { None } else { stuck };
        };
        for goal in &problem.goals {
            if explain::is_panic(goal) {
                self.open.insert(key);
                self.drop_rules(key, &[Kind::Panics], None);
                let message = explain::panic(goal, &|name| self.callee(name), &|name| self.ruled(name, Kind::Panics));
                self.explain(key, Reason { line: goal.line, message, goal: goal.text.clone() });
            } else if !self.break_rule(key, goal) {
                return stuck;
            }
        }
        None
    }

    /// Take back the rule that a goal is for. False if the function never had one.
    fn break_rule(&mut self, key: usize, goal: &Goal) -> bool {
        let kind = if explain::of_invariant(goal).is_some() { Kind::Invariant } else { Kind::Ensures };
        self.drop_rules(key, &[kind], Some(&explain::rule(goal)));
        self.entries[key].rules.iter().any(|r| r.kind == kind)
    }

    /// Try the invariants of a function one by one if they fail together. Gives whether there is something new to ask, and the problems
    /// of the other functions. What a function on trial says otherwise can come from the invariants that it lacks.
    fn go_on_trying(&mut self, problems: &[Problem], is_plain: bool) -> (bool, Vec<Problem>) {
        let mut failures: BTreeMap<usize, String> = BTreeMap::new();
        let mut owners = vec![];
        for problem in problems {
            let copies = if is_plain { &self.plain_copies } else { &self.copies };
            let owner = match self.invariant_lines.get(&problem.line).filter(|_| problem.file == PROOF) {
                Some(&key) => Some(key),
                None => get(copies, &problem.file).and_then(|(file, copy)| self.owner(*file, copy.original(problem.line, problem.column))),
            };
            let goal = problem.goals.iter().find(|goal| explain::of_invariant(goal).is_some());
            let why = goal.map(explain::rule).or_else(|| (problem.file == PROOF).then(|| explain::refusal(&problem.message)));
            failures.extend(owner.zip(why));
            owners.push(owner);
        }
        let mut moved = false;
        let mut ended = BTreeSet::new();
        for (key, mut trial) in std::mem::take(&mut self.trials) {
            let step = trial.next(failures.remove(&key));
            moved |= step.drop.is_some() || step.add.is_some();
            self.dropped.extend(step.drop.map(|i| (key, i)));
            if let Some(i) = step.add {
                self.dropped.remove(&(key, i));
            }
            let Some(failed) = step.end else {
                self.trials.insert(key, trial);
                continue;
            };
            if step.drop.is_none() {
                ended.insert(key); // so this answer is about what it ends with
            }
            for (i, why) in failed {
                self.explain(key, Reason::new(self.entries[key].rules[i].line, why));
            }
        }
        for (key, why) in failures {
            let live = self.entries[key].rules.iter().enumerate().filter(|(i, r)| r.kind == Kind::Invariant && !self.dropped.contains(&(key, *i)));
            let live: Vec<usize> = live.map(|(i, _)| i).collect();
            if live.len() > 1 && self.tried.insert(key) {
                self.dropped.extend(live[1..].iter().map(|&i| (key, i)));
                self.trials.insert(key, Trial::new(live, why));
                moved = true;
            }
        }
        let is_other =
            |owner: Option<usize>| !owner.is_some_and(|key| self.trials.contains_key(&key) || self.tried.contains(&key) && moved && !ended.contains(&key));
        let rest = problems.iter().zip(owners).filter(|(_, owner)| is_other(*owner)).map(|(problem, _)| problem.clone()).collect();
        (moved, rest)
    }

    /// Learn from code that Rattle refused before it proved anything.
    fn learn_refusal(&mut self, problem: &Problem, file: usize, offset: usize, owner: Option<usize>) {
        let of_cfg = problem.message.contains("cfg");
        // A word of Rattle's own used as a name, which no mark on a type could help.
        if problem.message.contains("is a keyword in a `.rt` file") {
            return self.no_marks(file, problem);
        }
        if let Some(key) = owner {
            let kept = (0..self.entries[key].rules.len()).any(|i| !self.dropped.contains(&(key, i)));
            if offset <= self.entries[key].function.body && kept {
                return self.drop_rules(key, &[Kind::Panics, Kind::Ensures], Some(&explain::refusal(&problem.message)));
            }
            if !self.open.contains(&key) && !self.unmarked.contains(&key) && !of_cfg {
                // Such as a `drop` that calls itself. Its callers are then checked as callers of one that may panic.
                self.unmarked.insert(key);
                self.drop_rules(key, &[Kind::Panics, Kind::Ensures, Kind::Invariant], None);
                return self.explain(key, Reason::new(problem.line, format!("Rattle can't say whether this panics: {}", problem.message)));
            }
        } else if !of_cfg {
            if self.exempt(file, offset) {
                return;
            }
            if self.mark_each_type() {
                return;
            }
        }
        self.no_marks(file, problem);
    }

    /// Give Rattle this file without marks and rules. A `cfg` needs that, for example, since only an `.rs` file can use one.
    fn no_marks(&mut self, file: usize, problem: &Problem) {
        self.plain.insert(file);
        let note = format!("Rattle can't say which functions in {} never panic: {}", self.files[file].name, problem.message);
        if !self.report.notes.iter().any(|each| each.starts_with(&note)) {
            self.note(format!("{note} (line {}).", problem.line));
        }
    }

    /// Mark each type that has a derive, and no longer the crate. That covers every type, and one with no derive can't be exempted,
    /// such as one that holds itself, or one with a field whose drop may panic. False if the last copy was like that.
    fn mark_each_type(&mut self) -> bool {
        if !self.built_each_type && !self.each_type {
            self.each_type = true;
            self.partial.clear();
        }
        !self.built_each_type
    }

    /// Ask nothing of the derives of the type at an offset, or just below it. False if the last copy didn't either.
    fn exempt(&mut self, file: usize, offset: usize) -> bool {
        let of = &self.files[file];
        let line = of.line(offset);
        let around = of.types.iter().find(|(start, end)| of.line(*start) <= line + 3 && line <= of.line(*end));
        let Some(&(at, _)) = around else { return false };
        self.partial.insert((file, at));
        !self.built_partial.contains(&(file, at))
    }

    fn drop_rules(&mut self, key: usize, kinds: &[Kind], message: Option<&str>) {
        if kinds.contains(&Kind::Invariant) {
            self.trials.remove(&key);
        }
        for i in 0..self.entries[key].rules.len() {
            let Rule { kind, line, .. } = self.entries[key].rules[i];
            if kinds.contains(&kind)
                && self.dropped.insert((key, i))
                && let Some(message) = message
            {
                self.explain(key, Reason::new(line, message));
            }
        }
    }

    fn explain(&mut self, key: usize, reason: Reason) {
        let reasons = &mut self.entries[key].verdict.reasons;
        if !reasons.iter().any(|r| r.line == reason.line && r.message == reason.message) {
            reasons.push(reason);
        }
    }

    fn conclude(&mut self, proved: bool) {
        for key in 0..self.entries.len() {
            if self.is_aside(key) {
                continue;
            }
            let entry = &mut self.entries[key];
            let marked = proved && !self.plain.contains(&entry.file);
            if self.open.contains(&key) {
                entry.verdict.panics = "may";
            } else if marked && !self.unmarked.contains(&key) {
                entry.verdict.panics = if entry.rules.iter().any(|r| r.kind == Kind::Panics) { "only when its rule says" } else { "never" };
            }
            for (i, shown) in entry.verdict.rules.iter_mut().enumerate().filter(|(i, _)| entry.rules[*i].kind != Kind::Decreases) {
                if self.dropped.contains(&(key, i)) {
                    shown.proved = "no";
                } else if marked {
                    shown.proved = if entry.rules[i].kind == Kind::Requires { "callers" } else { "yes" };
                }
            }
            entry.verdict.reasons.sort_by_key(|r| r.line);
        }
    }
}

fn unknown(file: &File, function: &Function, name: String, id: String) -> Verdict {
    Verdict {
        file: file.name.clone(),
        name,
        line: file.line(function.start),
        end_line: file.line(function.end - 1),
        safe: "unknown",
        panics: "unknown",
        reasons: vec![],
        rules: vec![],
        id,
        ends: "not asked",
        example: None,
        promise: None,
        assumes_type_parameters: function.generic,
    }
}

/// Let a crate's code use its own name for a library that is built under another one. No line moves.
fn call_it(name: &str, library: &str, package: &mut Package) {
    let mut is_said = false;
    for (file, made) in &mut package.files {
        let whole = text(made);
        let words = tokens(&whole);
        for i in (2..words.len()).rev().filter(|&i| words[i].is(name) && words[i - 1].is("crate") && words[i - 2].is("extern")) {
            let has_name = words.get(i + 1).is_some_and(|t| t.is("as"));
            is_said |= *file == package.root && !has_name;
            let said = if has_name { library.to_string() } else { format!("{library} as {name}") };
            let (before, after) = (string(&whole[..words[i].start]), string(&text(made)[words[i].start + name.chars().count()..]));
            *made = before + &said + &after;
        }
    }
    if let Some(root) = package.files.get_mut(&package.root).filter(|_| !is_said) {
        *root += &format!("\n#[allow(unused_extern_crates)]\nextern crate {library} as {name};\n");
    }
}

/// `unsafe` for each block such as `extern "C" { .. }`. It says what Rust before the 2024 edition took for granted, and Rattle wants to hear it:
/// nobody checks what the block declares. A function that uses any of it still isn't proved.
pub fn foreign(text: &[char]) -> Vec<(usize, String)> {
    let items = tokens(text);
    let (mut found, mut i) = (vec![], 0);
    while i < items.len() {
        // What is in a macro is the macro's to read.
        if says(&items, i, &["!"]) && i > 0 && items[i - 1].is_word() {
            let open = if items[i - 1].is("macro_rules") { i + 2 } else { i + 1 };
            if items.get(open).is_some_and(|t| t.is_in(&["(", "[", "{"])) {
                i = closing(&items, open);
            }
        } else if items[i].is("extern") && !(i > 0 && items[i - 1].is("unsafe")) {
            let open = if items.get(i + 1).is_some_and(|t| t.text.starts_with('"')) { i + 2 } else { i + 1 };
            if says(&items, open, &["{"]) {
                found.push((items[i].start, "unsafe ".to_string()));
            }
        }
        i += 1;
    }
    found
}

/// The SHA-256 of each file.
pub fn digests<'a>(files: impl IntoIterator<Item = &'a (String, Text)>) -> serde_json::Map<String, serde_json::Value> {
    files.into_iter().map(|(name, text)| (name.clone(), json!(sha256(string(text).as_bytes())))).collect()
}

/// The files of a crate, after the name of its library. Those of the crates that it uses come after.
pub fn sources(of: &Arc<Crate>) -> Vec<Source> {
    let mut found = vec![];
    for one in [of.clone()].into_iter().chain(of.closure()).filter(|c| !c.folder.as_os_str().is_empty()) {
        add_sources(&one.folder, &one.library, true, &mut found);
    }
    found
}

fn add_sources(folder: &std::path::Path, library: &str, is_top: bool, found: &mut Vec<Source>) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        let is_other = |name: &str| ["tests", "benches", "examples", "target", "build.rs"].contains(&name);
        if is_top && entry.file_name().to_str().is_some_and(is_other) {
            continue;
        }
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            add_sources(&path, library, false, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            found.extend(std::fs::read(&path).map(|bytes| (library.to_string(), text(&String::from_utf8_lossy(&bytes)))));
        }
    }
}
