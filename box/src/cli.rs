//! The commands of `box`.

use crate::blood::{self, Program};
use crate::check::{self, Checked};
use crate::package::Package;
use crate::source::{self, Declared};
use crate::{Stop, Unavailable, report, verdicts};
use grotto_verdicts::Verdict;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const HELP: &str = "Review Blood compiler checks and prove selected function contracts.

box check [FOLDER]       say it for a person: a line for each function, and each check that stays in the program
box verdicts [FOLDER]    say it for other programs, as `verdicts-1`: a verdict for each function, what was asked of it, and why
box contracts [FOLDER]   list each function's `requires` and `ensures`, with the digest that a person approves. By default this asks Blood nothing
box functions FILE       list the functions of a file, for an editor. This asks Blood nothing
box report [FOLDER]      run package tests and report the API and checks. Use an isolated environment for untrusted packages
box claims FILE --out DIR   answer the claims of a request from Rat, each on its own. Blood checks, safety, postcondition and equality
box setup                say which Blood is here, and whether this Box was tried with it
box antt --help          prove or replay selected Blood definitions with AnTT, optionally against a C++ model from Lox

FOLDER is the folder of a package, which has its `package.blood`. Without it, Box takes the folder that it is run in.

Blood's compiler proves that a check of arithmetic or of bounds can't fail, and then takes the check out. `blood profile --prove`
lists those checks for each function. In `box check` and `box verdicts` a function whose listed checks are all proved
is `partial`, with the reason. `box antt` uses Blood 0.0.25, 0.0.26, 0.0.28 or 0.0.29 and two kernels to check separate claims about a model of
the selected source. Its reports use the tool name `box-antt`. Compare each report with one from the same tool.

Blood checks a function's `requires` and `ensures` while the program runs, so whoever deletes one deletes a check. A person can
approve a contract in the editor, and the editor can export what was approved to a file for the project to keep.

Options of `box check` and `box contracts`:
  --approved FILE   also fail if a contract isn't the one that was approved, going by a file that the editor exported
  --require-reviewed FILE
                    require a nonempty review of every stated contract, with no unchecked entries
  --json            write `box-check-1` or `box-contracts-1` for another program
Option of `box check`:
  --sites           include each compiler check site and the reason for an unavailable list. Implies --json
Option of `box contracts`:
  --reconcile       compare declarations with Blood's full function map, including private names
Option of `box functions`:
  --visible         read a JSON object from standard input, with the text of files by full path, and use it in place of what is saved

Box uses `BOX_BLOOD`, then `BLOOD`, then `blood` on PATH. It reads the answers of Blood 0.0.24, 0.0.25, 0.0.26, 0.0.28 and 0.0.29, and of no
other version, because they change from one version to the next.

For check and verdicts, exit 0 means Blood read every function and proved every listed check. Exit 1 includes open checks,
skipped functions and a refused package. Exit 2 means there is no usable answer.
For check and contracts, a failed review gives 1. With --approved, a changed or deleted contract fails the review.
With --require-reviewed, an empty review, a missing contract or an unchecked entry also fails.
Contracts asks Blood only with --reconcile. An unavailable or incomplete comparison gives 2, even if the review passed.
Setup gives 0 for a supported Blood and 2 otherwise.
";

fn say(line: &str) {
    // A reader such as `head` may have stopped listening.
    let _ = writeln!(std::io::stdout(), "{line}");
}

fn complain(why: &str) {
    let _ = writeln!(std::io::stderr(), "box: {why}");
}

/// The folder of the package that a command is about, as the command line names it.
fn folder(words: &[String]) -> Result<PathBuf, String> {
    match words {
        [] => Ok(PathBuf::from(".")),
        [one] if !one.starts_with('-') => Ok(PathBuf::from(one)),
        _ => Err("This takes one folder.".to_string()),
    }
}

/// What the words after `check` or `contracts` ask for.
struct Asked {
    folder: PathBuf,
    /// A file of approved rules to hold the package to.
    approved: Option<PathBuf>,
    strict: bool,
    reconcile: bool,
    sites: bool,
    json: bool,
}

fn asked(words: &[String], contracts: bool) -> Result<Asked, String> {
    let mut found = Asked { folder: PathBuf::from("."), approved: None, strict: false, reconcile: false, sites: false, json: false };
    let (mut words, mut folders) = (words.iter(), 0);
    while let Some(word) = words.next() {
        let (option, value) = word.split_once('=').map_or((word.as_str(), None), |(key, value)| (key, Some(value)));
        if matches!(option, "--approved" | "--require-reviewed") {
            if found.approved.is_some() {
                return Err("Choose one of `--approved` and `--require-reviewed` once.".into());
            }
            let file = value.or_else(|| words.next().map(String::as_str)).filter(|f| !f.is_empty() && !f.starts_with("--"));
            found.approved = Some(file.ok_or_else(|| format!("`{option}` needs a file."))?.into());
            found.strict = option == "--require-reviewed";
        } else if word == "--json" {
            found.json = true;
        } else if contracts && word == "--reconcile" {
            found.reconcile = true;
        } else if !contracts && word == "--sites" {
            found.sites = true;
            found.json = true;
        } else if word.starts_with('-') {
            return Err(format!("This has no option `{word}`. `box --help` lists what it takes."));
        } else {
            folders += 1;
            found.folder = PathBuf::from(word);
        }
    }
    if folders > 1 { Err("This takes one folder.".to_string()) } else { Ok(found) }
}

/// `1 function` or `3 functions`.
fn functions(count: usize) -> String {
    if count == 1 { "1 function".to_string() } else { format!("{count} functions") }
}

/// What a check gave, for a person: a line for each function, and under it each check that stays in the program.
fn show(checked: &Checked) {
    let outcome = &checked.outcome;
    let all = &outcome.verdicts.functions;
    let read = outcome.blood.as_ref().map_or(String::new(), |line| format!(", as {line} reads it"));
    say(&format!("{}{read}", outcome.verdicts.unit.as_deref().unwrap_or_default()));
    let width = all.iter().map(|each| each.function.chars().count()).max().unwrap_or(0);
    let mut file = "";
    for (each, beside) in all.iter().zip(&outcome.beside) {
        if each.file != file {
            file = &each.file;
            say(file);
        }
        // The mark goes by the verdict, as the editor's does.
        let mark = match each.verdict {
            Verdict::Proved => "✓",
            Verdict::Partial => "!",
            Verdict::Unknown => "?",
            _ => "✗",
        };
        say(&format!("  {mark} {:<width$}  {}", each.function, beside.sentence));
        for (at, why) in each.why.iter().enumerate() {
            if beside.stops.contains(&at) {
                say(&format!("      {}", why.message.strip_suffix(verdicts::STAYS).unwrap_or(&why.message)));
            } else if why.cause == verdicts::STRANGE {
                say(&format!("      {}", why.message));
            }
        }
    }
    checked.approvals.iter().for_each(|each| say(&check::standing(each)));
    let listed = outcome.beside.iter().filter_map(|each| each.checks);
    let proved: usize = listed.clone().map(|checks| checks.proved).sum();
    let remaining: usize = listed.clone().map(|checks| checks.remaining).sum();
    let none = listed.clone().filter(|checks| checks.proved + checks.remaining == 0).count();
    let unknown = all.len() - listed.count();
    let total = proved + remaining;
    let label = if total == 1 { "check" } else { "checks" };
    say(&format!(
        "{} · {total} listed {label} · {proved} proved · {remaining} at runtime · {} with no checks · {unknown} without an answer.",
        functions(all.len()),
        functions(none)
    ));
    say("Blood lists checks of arithmetic and of bounds, and proves nothing else. It checks a `requires` and an `ensures` while the program runs.");
}

/// The contracts of a package's functions, for a person.
fn list(found: &[verdicts::Found], approvals: &[grotto_verdicts::approved::Approval]) {
    let (mut file, mut stated) = ("", 0);
    for each in found {
        let Some(promise) = each.promise() else { continue };
        stated += 1;
        if each.file != file {
            file = &each.file;
            say(file);
        }
        say(&format!("  {}, line {}", each.name, each.declared.line));
        say(&format!("      {}", each.head));
        each.clauses.iter().for_each(|(clause, _)| say(&format!("      {}", clause.said)));
        say(&format!("      digest {}", promise["digest"].as_str().unwrap_or_default()));
    }
    approvals.iter().for_each(|each| say(&check::standing(each)));
    say(&format!("{stated} of {} state{} a contract.", functions(found.len()), if stated == 1 { "s" } else { "" }));
}

fn missing(required: Option<&check::Required>, empty: bool) {
    if let Some(required) = required {
        if empty {
            say("The file has no approved contracts. A strict review needs at least one.");
        }
        for (file, function) in &required.missing {
            say(&format!("The contract of `{function}` in {file} needs review."));
        }
    }
}

/// The functions of one file, with their places in bytes. This proves nothing.
pub fn outline(file: &Path, visible: Option<&Value>) -> Result<Value, Unavailable> {
    let full = std::path::absolute(file).map_err(|error| Unavailable(format!("Box can't find {}: {error}.", file.display())))?;
    let (package, name) = Package::of(&full)?;
    let shown = visible.and_then(|texts| texts[full.to_string_lossy().as_ref()].as_str());
    let text = match shown {
        Some(text) => text.to_string(),
        None => package.text(&name)?,
    };
    let declared: Vec<Declared> = source::declared(&text).into_iter().filter(|each| each.has_body).collect();
    let names = verdicts::names(&declared);
    let listed = |(each, id): (&Declared, &String)| json!({"id": id, "name": each.last(), "shown": each.shown(), "bytes": [each.bytes.0, each.bytes.1], "nameBytes": [each.name_bytes.0, each.name_bytes.1]});
    Ok(json!({
        "format": "box-functions-1", "proof": false, "source": check::sha256(text.as_bytes()),
        "functions": declared.iter().zip(&names).map(listed).collect::<Vec<_>>(),
        "folder": package.folder.to_string_lossy(), "file": name, "files": package.files,
    }))
}

fn run(command: &str, words: &[String]) -> Result<u8, Stop> {
    match command {
        "check" => {
            let asked = asked(words, false).map_err(Unavailable)?;
            let checked = check::check_with_review(&Program::at(&asked.folder), &asked.folder, asked.approved.as_deref(), asked.strict)?;
            if asked.json {
                let report = if asked.sites { checked.site_report() } else { checked.report() };
                say(&serde_json::to_string_pretty(&report).unwrap_or_default());
            } else {
                show(&checked);
                missing(checked.required.as_ref(), checked.approvals.is_empty());
            }
            if let Some(said) = &checked.outcome.said {
                complain(said);
            }
            Ok(checked.status())
        }
        "contracts" => {
            let asked = asked(words, true).map_err(Unavailable)?;
            let mut inventory = check::inventory(&asked.folder, asked.approved.as_deref(), asked.strict)?;
            if asked.reconcile {
                inventory.reconcile(&asked.folder, &Program::at(&asked.folder))?;
            }
            if asked.json {
                say(&serde_json::to_string_pretty(&inventory.report()).unwrap_or_default());
            } else {
                list(&inventory.found, &inventory.approvals);
                missing(inventory.required.as_ref(), inventory.approvals.is_empty());
                if let Some(comparison) = &inventory.reconciliation {
                    say(&comparison.summary());
                }
            }
            Ok(inventory.status())
        }
        "verdicts" => {
            let folder = folder(words).map_err(Unavailable)?;
            let outcome = check::check(&Program::at(&folder), &folder, None)?.outcome;
            say(outcome.verdicts.write().trim_end());
            if let Some(said) = &outcome.said {
                complain(said);
            }
            Ok(outcome.status)
        }
        "report" => {
            let package = Package::read(&folder(words).map_err(Unavailable)?)?;
            let before = check::sources(&package)?;
            let blood = Program::at(&package.folder);
            // A registry report runs the package's tests. Refuse unsupported compilers before that happens.
            let version = verdicts::tried(&blood).map_err(|untried| Unavailable(untried.said))?;
            let found = report::look(&blood, &package)?;
            if found["compiler"] != version || check::sources(&Package::read(&package.folder)?)? != before {
                return Err(Unavailable("The compiler or the package changed during the report. Run it again.".into()).into());
            }
            // A registry's report ends without a line end, and so does this.
            let _ = write!(std::io::stdout(), "{}", report::dump(&found));
            Ok(0)
        }
        "claims" => crate::claims::run(words).map_err(|why| Unavailable(why).into()),
        "setup" => {
            let [] = words else { return Err(Unavailable("This takes no more words.".to_string()).into()) };
            say(concat!("box ", env!("CARGO_PKG_VERSION")));
            let line = verdicts::tried(&Program::at(Path::new("."))).map_err(|untried| Unavailable(untried.said))?;
            say(&format!("{line}, which is a version that this Box was tried with"));
            Ok(0)
        }
        "functions" => {
            let (options, files): (Vec<&String>, Vec<&String>) = words.iter().partition(|word| word.starts_with('-'));
            let ([file], true) = (files.as_slice(), options.iter().all(|option| *option == "--visible")) else {
                return Err(Unavailable("This takes one file, and the option `--visible`.".to_string()).into());
            };
            let mut visible = None;
            if !options.is_empty() {
                let mut text = String::new();
                std::io::stdin().read_to_string(&mut text).map_err(|error| Unavailable(format!("Box can't read the visible text: {error}.")))?;
                visible = Some(serde_json::from_str::<Value>(&text).map_err(|error| Unavailable(format!("The visible text is no JSON: {error}.")))?);
            }
            say(&outline(Path::new(file), visible.as_ref())?.to_string());
            Ok(0)
        }
        other => Err(Unavailable(format!("Box has no command `{other}`. `box --help` lists what it takes.")).into()),
    }
}

/// Runs the command line, and gives the exit status.
pub fn main() -> u8 {
    // Preserve OS paths and let the companion handle its own help and exit codes.
    if std::env::args_os().nth(1).is_some_and(|word| word == "antt") {
        let args = std::iter::once("box antt".into()).chain(std::env::args_os().skip(2));
        return box_antt::run(args).try_into().unwrap_or(2);
    }
    let words: Vec<String> = std::env::args_os().skip(1).map(|word| word.to_string_lossy().into_owned()).collect();
    if words.is_empty() || words.iter().any(|word| word == "--help" || word == "-h") {
        say(HELP.trim_end());
        return if words.is_empty() { 2 } else { 0 };
    }
    if words[0] == "--version" {
        say(concat!("box ", env!("CARGO_PKG_VERSION")));
        return 0;
    }
    blood::stop_with_us();
    match run(&words[0], &words[1..]) {
        Ok(status) => status,
        Err(Stop::Refused(why)) => {
            complain(&format!("Blood refuses the package: {why}"));
            1
        }
        Err(Stop::Unavailable(why)) => {
            complain(&why);
            2
        }
    }
}
