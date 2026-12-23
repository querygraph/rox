//! What the build scripts of a package and of the crates that it uses say, for `rox check --build-scripts`.
//!
//! Cargo runs them for Rattle's target, as it does before any build, in a folder of ours. So this runs code of all those crates.
//! What a script finds out depends on the `rustc` that is here.

use crate::Unavailable;
use crate::cargo::TARGET;
use crate::conditions::around;
use crate::source::{Text, Token, closing, line_ends, on_one_line, says, text, tokens};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

/// How a `cfg` that a script sets is written among the features.
pub const SET: &str = "cfg:";

/// What one script said.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Said {
    /// Such as `has_atomics` or `version="1"`.
    pub cfgs: Vec<String>,
    /// Where it wrote its files.
    pub out: PathBuf,
}

/// Have Cargo run them, and say what each said, by the id of its package.
pub fn run(manifest: &Path) -> Result<BTreeMap<String, Said>, Unavailable> {
    let done = Command::new("cargo")
        .args(["check", "--lib", "--keep-going", "--locked", "--offline", "--message-format=json", "--target", TARGET])
        .args(["--config", "profile.dev.panic=\"abort\""])
        .arg(format!("--manifest-path={}", manifest.display()))
        .current_dir(manifest.parent().unwrap_or(Path::new("/")))
        .env("RUSTUP_AUTO_INSTALL", "0")
        .env("CARGO_TARGET_DIR", crate::rattle::cache().join("scripts"))
        .output()
        .map_err(|_| Unavailable("Cargo isn't there to run the build scripts.".to_string()))?;
    let said = read(&String::from_utf8_lossy(&done.stdout));
    if said.is_empty() && !done.status.success() {
        let why = String::from_utf8_lossy(&done.stderr);
        let first = why.lines().find(|line| line.starts_with("error")).unwrap_or_default();
        return Err(Unavailable(format!("Cargo couldn't run the build scripts for {TARGET}. {first}\nYou may need `rustup target add {TARGET}`.")));
    }
    Ok(said)
}

/// What Cargo's messages say about the scripts that ran. A crate that doesn't build for the target has no say in that.
pub fn read(messages: &str) -> BTreeMap<String, Said> {
    let ran = messages.lines().filter_map(|line| serde_json::from_str::<Value>(line).ok()).filter(|m| m["reason"] == "build-script-executed");
    let said = ran.filter_map(|m| {
        let cfgs = m["cfgs"].as_array()?.iter().filter_map(|c| Some(c.as_str()?.to_string())).collect();
        // A crate that another build script uses is also built for this machine.
        let out = PathBuf::from(m["out_dir"].as_str()?);
        out.iter().any(|part| part == TARGET).then_some(())?;
        Some((m["package_id"].as_str()?.to_string(), Said { cfgs, out }))
    });
    said.collect()
}

/// The file with the text of each file that it includes, on the line of the `include!`, so that every other line stays where it was.
/// And which files those are.
pub fn included(whole: &[char], path: &Path, out: Option<&Path>) -> (Text, Vec<PathBuf>) {
    let items = tokens(whole);
    let (mut made, mut read, mut at) = (vec![], vec![], 0);
    // In a macro's rules, a path that isn't whole is from the file that calls it.
    let rules: Vec<_> =
        (0..items.len()).filter(|&i| says(&items, i, &["macro_rules", "!"]) && i + 3 < items.len()).map(|i| i..closing(&items, i + 3)).collect();
    let in_rules = |i: usize| rules.iter().any(|all| all.contains(&i));
    for i in 0..items.len() {
        if !(items[i].is("include") && says(&items, i + 1, &["!"]) && i + 2 < items.len()) || items[i].start < at {
            continue;
        }
        let end = closing(&items, i + 2);
        let is_whole = items[i + 2..end].iter().any(|t| t.is("env"));
        let Some(from) = items.get(i + 3..end).filter(|_| is_whole || !in_rules(i)).and_then(|given| named(given, path, out)) else { continue };
        // Rattle takes only so much, and a table of a megabyte tells nobody anything.
        let Some(found) = std::fs::read_to_string(&from).ok().filter(|found| found.len() < 200_000 && from != path) else { continue };
        let first = if says(&items, i.saturating_sub(2), &["std", "::"]) || says(&items, i.saturating_sub(2), &["core", "::"]) { i - 2 } else { i };
        // An attribute is about all that the file has.
        if first > 0 && items[first - 1].is("]") {
            continue;
        }
        let (whole_file, more) = included(&text(&found), &from, out);
        let Some(one) = on_one_line(&whole_file).filter(|_| !names_files(&whole_file)) else { continue };
        // In a body, it can be the start of a longer expression.
        let is_apart = first == 0 || items[first - 1].is_in(&[";", "{", "}"]);
        let is_item = is_apart && (around(&items, first).is_none_or(|open| open >= 2 && items[open - 2].is("mod")) || begins_with_an_item(&whole_file));
        let last = if is_item && says(&items, end + 1, &[";"]) { end + 1 } else { end };
        read.extend([from].into_iter().chain(more));
        made.extend(&whole[at..items[first].start]);
        made.extend(if is_item { one } else { ['('].into_iter().chain(one).chain([')']).collect() });
        at = items[last].end;
        made.extend(line_ends(&whole[items[first].start..at]));
    }
    made.extend(&whole[at..]);
    (made, read)
}

/// Whether some code begins with what can't be the start of an expression.
fn begins_with_an_item(code: &[char]) -> bool {
    let (items, mut at) = (tokens(code), 0);
    while says(&items, at, &["#", "["]) {
        at = closing(&items, at + 1) + 1;
    }
    items.get(at).is_some_and(|t| t.is_in(&["pub", "mod", "use", "struct", "enum", "impl", "trait", "type", "fn", "static", "extern", "macro_rules"]))
}

/// Whether some code leads to other files. `rustc` looks for those next to the file that has the code.
fn names_files(code: &[char]) -> bool {
    let items = tokens(code);
    let is_module = |i: usize| items[i].is("mod") && says(&items, i + 2, &[";"]);
    (0..items.len()).any(|i| is_module(i) || items[i].is_in(&["include", "include_str", "include_bytes"]) && says(&items, i + 1, &["!"]))
}

/// The file that `include!` is given: `"a.rs"`, or `concat!(env!("OUT_DIR"), "/a.rs")`.
fn named(given: &[Token], path: &Path, out: Option<&Path>) -> Option<PathBuf> {
    let inside = |t: &Token| t.text.strip_prefix('"').and_then(|t| t.strip_suffix('"')).filter(|t| !t.contains('\\')).map(str::to_string);
    let words: Vec<&str> = given.iter().map(|t| t.text.as_str()).collect();
    match words[..] {
        [_] | [_, ","] => Some(path.parent()?.join(inside(&given[0])?)),
        ["concat", "!", "(", "env", "!", "(", "\"OUT_DIR\"", ")", ",", _, ")"]
        | ["concat", "!", "(", "env", "!", "(", "\"OUT_DIR\"", ")", ",", _, ",", ")"] => Some(out?.join(inside(&given[9])?.trim_start_matches('/'))),
        _ => None,
    }
}
