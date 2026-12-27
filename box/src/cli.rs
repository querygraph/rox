//! `box verdicts`, `box functions` and `box report`.

use crate::blood::{self, Program};
use crate::package::Package;
use crate::source::{self, Declared};
use crate::{Stop, Unavailable, report, verdicts};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const HELP: &str = "Say what Blood's compiler proved about each function of a package.

box verdicts [FOLDER]   say it for other programs, as `verdicts-1`: a verdict for each function, what was asked of it, and why
box functions FILE      list the functions of a file, for an editor. This asks Blood nothing
box report [FOLDER]     say what a registry keeps about the package: its public functions, what its tests did, and the checks

FOLDER is the folder of a package, which has its `package.blood`. Without it, Box takes the folder that it is run in.

Blood's compiler proves that a check of arithmetic or of bounds can't fail, and then takes the check out. `blood profile --prove`
lists those checks for each function. Box reports that list and proves nothing by itself, so it never calls a function proved:
a function whose listed checks are all proved is `partial`, with the reason.

Option of `box functions`:
  --visible   read a JSON object from standard input, with the text of files by full path, and use it in place of what is saved

Box runs the program `blood`, or the one that `BOX_BLOOD` names.

Exit status: 0 if Blood's prover read every function and proved every check that it lists, 1 if not, which includes a package
that Blood refuses, and 2 if there is no answer.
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

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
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
        "format": "box-functions-1", "proof": false, "source": sha256(text.as_bytes()),
        "functions": declared.iter().zip(&names).map(listed).collect::<Vec<_>>(),
        "folder": package.folder.to_string_lossy(), "file": name, "files": package.files,
    }))
}

fn run(command: &str, words: &[String]) -> Result<u8, Stop> {
    match command {
        "verdicts" => {
            let package = Package::read(&folder(words).map_err(Unavailable)?)?;
            let outcome = verdicts::of(&Program::at(&package.folder), &package)?;
            say(outcome.verdicts.write().trim_end());
            if let Some(said) = &outcome.said {
                complain(said);
            }
            Ok(outcome.status)
        }
        "report" => {
            let package = Package::read(&folder(words).map_err(Unavailable)?)?;
            let found = report::look(&Program::at(&package.folder), &package)?;
            // A registry's report ends without a line end, and so does this.
            let _ = write!(std::io::stdout(), "{}", report::dump(&found));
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
