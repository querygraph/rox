//! Make a copy of a crate that Rattle can check, for a project to use in its place.
//!
//! The project's own Cargo.toml chooses the copy, with `[patch]`. Then `rustc` builds what was proved, and not something else.
//! Two things change. An unchecked operation becomes a checked one: where the original has undefined behavior, the copy panics.
//! And an `impl` that Rattle can't read goes, or a macro's call that writes one. Without this module, Rox may not do that alone, since
//! what stays could mean something else to `rustc`. Here `rustc` builds the same reduced code, so the proof is about what runs.

use crate::krate::{self, Crate, Visible};
use crate::rattle::Build;
use crate::report::{Place, Report};
use crate::source::{Text, Token, before, blank, body_or_end, closing, functions, says, string, tokens};
use crate::{Unavailable, at, cargo, check, rounds};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;

pub const FOLDER: &str = "roxified";
/// The file in a copy that says what changed.
pub const RECORD: &str = "ROXIFIED.md";
/// The same for programs, such as a registry.
pub const ABOUT: &str = "roxified.json";
const NOTE: &str = "\n// `rox roxify` changed this file. ROXIFIED.md says where.\n";
/// How often to remove what Rattle can't read and check again.
const ROUNDS: usize = 20;
/// Cargo's own records of the original, which aren't true of the copy.
const RECORDS: [&str; 7] = ["target", ".cargo-ok", ".cargo_vcs_info.json", ".cargo-checksum.json", "Cargo.toml.orig", "Cargo.lock", ".git"];
/// Each unchecked method, its checked twin, and what follows the twin's arguments.
const METHODS: [(&str, &str, &str); 6] = [
    ("get_unchecked", "get", ".unwrap()"),
    ("get_unchecked_mut", "get_mut", ".unwrap()"),
    ("unwrap_unchecked", "unwrap", ""),
    ("unchecked_add", "checked_add", ".unwrap()"),
    ("unchecked_sub", "checked_sub", ".unwrap()"),
    ("unchecked_mul", "checked_mul", ".unwrap()"),
];
/// The same for functions that are called by a path, with the types that the path may end in.
const FUNCTIONS: [(&str, &str, &[&str]); 3] = [
    ("from_utf8_unchecked", "from_utf8", &["str", "String"]),
    ("from_u32_unchecked", "from_u32", &["char"]),
    ("new_unchecked", "new", &["NonNull", "NonZero", "NonZeroU8", "NonZeroU16", "NonZeroU32", "NonZeroU64", "NonZeroU128", "NonZeroUsize"]),
];
const OPEN: [&str; 14] = [
    "MIT",
    "MIT-0",
    "Apache-2.0",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "0BSD",
    "ISC",
    "Zlib",
    "Unlicense",
    "CC0-1.0",
    "MPL-2.0",
    "BSL-1.0",
    "Unicode-3.0",
    "Unicode-DFS-2016",
];

/// Whether a licence is one that lets us change the code. `/` is an old way to say `OR`.
pub fn is_open(licence: &str) -> bool {
    let plain = licence.replace('/', " OR ").replace(['(', ')'], " ").replace(" WITH LLVM-exception", "");
    // Each part that `AND` joins has to be open, and one choice of an `OR` is enough. With both, this asks for more than it must.
    !plain.trim().is_empty() && plain.split(" AND ").all(|part| part.split(" OR ").any(|one| OPEN.contains(&one.trim())))
}

/// The text with checked operations, and the line of each change. `own` are the functions that the crate has itself.
pub fn checked(from: &[char], own: &[String]) -> (Text, Vec<usize>) {
    let items = tokens(from);
    let mut edits: Vec<(usize, usize, &str)> = vec![];
    let mut lines = vec![];
    let line = |item: &Token| from[..item.start].iter().filter(|c| **c == '\n').count() + 1;
    for (i, item) in items.iter().enumerate() {
        if !item.is_word() || !says(&items, i + 1, &["("]) || i == 0 || own.contains(&item.text) {
            continue;
        }
        let after = items[closing(&items, i + 1)].end;
        let twin = if items[i - 1].is(".") {
            METHODS.iter().find(|m| item.is(m.0)).map(|m| (m.1, m.2))
        } else if says(&items, i - 1, &["::"]) && i > 1 {
            FUNCTIONS.iter().find(|f| item.is(f.0) && items[i - 2].is_in(f.2)).map(|f| (f.1, ".unwrap()"))
        } else {
            None
        };
        if let Some((name, end)) = twin {
            edits.push((item.start, item.end, name));
            edits.push((after, after, end));
            lines.push(line(item));
        } else if item.is("unreachable_unchecked") && !items[i - 1].is("fn") {
            let mut first = i;
            while first > 1 && items[first - 1].is("::") && items[first - 2].is_word() {
                first -= 2;
            }
            edits.push((items[first].start, after, "unreachable!()"));
            lines.push(line(item));
        }
    }
    // One call may be inside another, so the ends may come in any order.
    edits.sort_by_key(|e| (e.0, e.1));
    let (mut made, mut done) = (Text::new(), 0);
    for (start, end, new) in edits {
        if start < done {
            continue;
        }
        made.extend_from_slice(&from[done..start]);
        made.extend(new.chars());
        done = end;
    }
    made.extend_from_slice(&from[done..]);
    (made, lines)
}

/// Cargo hides the warnings of a crate from a registry, but not those of a copy. So the copy's root hides them, and no file refuses them.
pub fn lenient(from: &[char], is_root: bool) -> Text {
    let (items, mut made) = (tokens(from), from.to_vec());
    for i in 0..items.len() {
        let is_name = |word: &str| says(&items, i, &["#", "!", "[", word, "="]); // Cargo gives these anyway
        if says(&items, i, &["#", "!", "[", "deny", "("]) || is_name("crate_name") || is_name("crate_type") {
            blank(&mut made, items[i].start..items[closing(&items, i + 2)].end);
        }
    }
    if is_root { "#![allow(warnings)] ".chars().chain(made).collect() } else { made }
}

pub struct Made {
    pub folder: PathBuf,
    pub changes: Vec<Change>,
    pub before: Report,
    pub now: Report,
    /// Where `rustc` stopped, if a copy that Rattle could check more of didn't build.
    pub unbuilt: Option<Place>,
    /// The crate that was copied, with its version.
    pub name: String,
}

/// Where a copy is made and tried.
struct Workshop<'a> {
    project: &'a Path,
    partial: &'a Path,
    each: &'a cargo::Found,
    original: &'a Crate,
    /// Where the finished copy goes.
    folder: &'a Path,
    /// For a crate of a copied repository: that copy, and where it is from. Such a crate changes where it lies.
    whole: Option<(&'a Path, &'a Origin)>,
}

impl Workshop<'_> {
    fn write(&self, draft: &Draft) -> Result<(), Unavailable> {
        if let Some((_, origin)) = self.whole {
            let (made, folder) = (self.original.with_files(&draft.files), &self.each.folder);
            save_each(folder, folder, made.own_texts(), &self.original.folder)?;
            let is_real = draft.changes.iter().any(Change::is_real);
            let _ = std::fs::remove_file(folder.join(RECORD));
            return if is_real { save(&folder.join(RECORD), &record(&draft.changes, &origin.said())) } else { Ok(()) };
        }
        let to = self.partial.join("copy");
        let _ = std::fs::remove_dir_all(&to);
        write(&self.each.folder, &to, self.original.with_files(&draft.files).own_texts(), &self.original.folder, &draft.changes)
    }

    /// The folder of the crate's root, from the crate's own.
    fn source(&self) -> PathBuf {
        let source = krate::resolve(&self.original.folder);
        source.strip_prefix(krate::resolve(&self.each.folder)).unwrap_or(Path::new("src")).to_path_buf()
    }

    /// What the copy is of, what made it, and each change. It says nothing about proofs, since `rox check --json` does.
    fn about(&self, draft: &Draft) -> Value {
        let (name, version) = self.each.name.split_once(' ').unwrap_or((&self.each.name, ""));
        let lock = std::fs::read_to_string(self.project.join("Cargo.lock")).unwrap_or_default().parse::<toml::Table>().unwrap_or_default();
        let is_it = |p: &&toml::Value| p.get("name").and_then(|n| n.as_str()) == Some(name) && p.get("version").and_then(|v| v.as_str()) == Some(version);
        let locked = lock.get("package").and_then(|p| p.as_array()).into_iter().flatten().find(is_it);
        let of_lock = |key: &str| locked.and_then(|p| p.get(key)).and_then(|v| v.as_str());
        let changes = draft.changes.iter().flat_map(|c| {
            let file = krate::relative(&self.source().join(&c.file), Path::new(""));
            let checked =
                c.checked.iter().map(|line| json!({"file": file, "line": line, "kind": "checked", "item": null, "why": "it had an unchecked operation"}));
            let removed = c.removed.iter().map(|r| {
                let kind = if r.has_default { "default" } else { "removed" };
                json!({"file": file, "line": r.line, "kind": kind, "item": r.words.trim_matches('`'), "why": r.why})
            });
            checked.chain(removed).collect::<Vec<_>>()
        });
        json!({
            "format": "roxified-1",
            "original": match self.whole {
                Some((repo, origin)) => json!({"name": name, "version": version, "source": origin.source(), "path": krate::relative(&self.each.folder, repo)}),
                None => json!({"name": name, "version": version, "source": of_lock("source"), "checksum": of_lock("checksum")}),
            },
            "rox": env!("CARGO_PKG_VERSION"), "rattle": grotto_prover::told("rattle"), "prover": grotto_prover::told("id"),
            "features": self.each.features, "target": crate::conditions::TARGET, "changes": changes.collect::<Vec<_>>(),
        })
    }

    /// Where `rustc` stops, when a small project uses the copy with the same features. This runs build scripts, as any build does.
    fn errors(&self, draft: &Draft) -> Result<Vec<Place>, Unavailable> {
        self.write(draft)?;
        if let Some((repo, _)) = self.whole {
            let done = Command::new("cargo")
                .args(["check", "--offline", "--quiet", "--message-format=json", "--manifest-path"])
                .arg(self.each.folder.join("Cargo.toml"))
                .arg("--target-dir")
                .arg(repo.join(TARGET))
                .current_dir(repo)
                .env("RUSTUP_AUTO_INSTALL", "0")
                .output()
                .map_err(|_| Unavailable("`rox roxify` needs Cargo.".to_string()))?;
            return stops(&done, repo, &self.original.folder);
        }
        let (name, version) = self.each.name.split_once(' ').unwrap_or((&self.each.name, "*"));
        let about = format!(
            "[package]\nname = \"try-a-copy\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[workspace]\n[lib]\npath = \"try.rs\"\n[dependencies.{name}]\nversion = \"={version}\"\ndefault-features = false\nfeatures = {:?}\n[patch.crates-io.{name}]\npath = \"copy\"\n",
            self.each.features
        );
        save(&self.partial.join("Cargo.toml"), &about)?;
        save(&self.partial.join("try.rs"), "")?;
        let lock = self.project.join("Cargo.lock");
        if lock.exists() {
            std::fs::copy(&lock, self.partial.join("Cargo.lock")).map_err(at(&lock))?;
        }
        let done = Command::new("cargo")
            .args(["check", "--offline", "--quiet", "--message-format=json", "--manifest-path"])
            .arg(self.partial.join("Cargo.toml"))
            .arg("--target-dir")
            .arg(self.partial.join("target"))
            .current_dir(self.project)
            .env("RUSTUP_AUTO_INSTALL", "0")
            .output()
            .map_err(|_| Unavailable("`rox roxify` needs Cargo.".to_string()))?;
        stops(&done, self.partial, &self.partial.join("copy").join(self.source()))
    }

    /// Put the finished copy in its place.
    fn finish(&self, draft: &Draft) -> Result<(), Unavailable> {
        let no = |error: serde_json::Error| Unavailable(error.to_string());
        if self.whole.is_some() {
            // A crate that gained nothing stays as its authors wrote it.
            let is_real = draft.changes.iter().any(Change::is_real);
            let plain = Draft { files: self.original.files.clone(), changes: vec![] };
            self.write(if is_real { draft } else { &plain })?;
            let _ = std::fs::remove_file(self.folder.join(ABOUT));
            return if is_real { save(&self.folder.join(ABOUT), &(serde_json::to_string_pretty(&self.about(draft)).map_err(no)? + "\n")) } else { Ok(()) };
        }
        self.write(draft)?;
        save(&self.partial.join("copy").join(ABOUT), &(serde_json::to_string_pretty(&self.about(draft)).map_err(no)? + "\n"))?;
        std::fs::rename(self.partial.join("copy"), self.folder).map_err(at(self.folder))
    }
}

/// Where `rustc` stopped, from what Cargo printed. A file's name counts from `base`, and a place from the folder of the crate's root.
fn stops(done: &std::process::Output, base: &Path, root: &Path) -> Result<Vec<Place>, Unavailable> {
    if done.status.success() {
        return Ok(vec![]);
    }
    let mut found = vec![];
    for line in String::from_utf8_lossy(&done.stdout).lines() {
        let said: Value = serde_json::from_str(line).unwrap_or_default();
        let message = &said["message"];
        for span in message["spans"].as_array().into_iter().flatten().filter(|s| message["level"] == "error" && s["is_primary"] == true) {
            // An error inside a macro counts where the macro is called.
            let mut span = span;
            while span["expansion"].is_object() {
                span = &span["expansion"]["span"];
            }
            let path = krate::resolve(&base.join(span["file_name"].as_str().unwrap_or_default()));
            let file = krate::relative(&path, &krate::resolve(root));
            let line = span["line_start"].as_u64().unwrap_or_default() as usize;
            found.push(Place { file, line, message: message["message"].as_str().unwrap_or_default().to_string() });
        }
    }
    if found.is_empty() {
        return Err(Unavailable(format!("Cargo can't build the copy.\n{}", String::from_utf8_lossy(&done.stderr).trim())));
    }
    Ok(found)
}

/// What changed in one file, by line. Every line stays where it was.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Change {
    pub file: String,
    pub checked: Vec<usize>,
    pub removed: Vec<Removed>,
}

impl Change {
    fn is_real(&self) -> bool {
        !(self.checked.is_empty() && self.removed.is_empty())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Removed {
    pub line: usize,
    /// A method's name, or how an item began.
    pub words: String,
    /// Whether its trait has a default that does the same work, so that nobody loses anything.
    pub has_default: bool,
    /// What Rattle or `rustc` said about it.
    pub why: String,
}

/// Where something that may go is, with the comments and attributes before it.
type Part = (std::ops::Range<usize>, Removed);

/// A crate's files on the way to a copy.
#[derive(Clone)]
struct Draft {
    files: Vec<(String, Text)>,
    changes: Vec<Change>,
}

impl Draft {
    /// Say in each file that changed that it did, as some licences ask. The note is there before a check, so that a report is about these very files.
    fn note(&mut self) {
        for ((_, file), change) in self.files.iter_mut().zip(&self.changes) {
            if change.is_real() && !string(file).ends_with(NOTE) {
                file.extend(NOTE.chars());
            }
        }
    }

    /// How many methods went for the default of their trait. Nobody loses those.
    fn overrides(&self) -> usize {
        self.changes.iter().flat_map(|c| &c.removed).filter(|r| r.has_default).count()
    }

    /// Remove the items at these places. False if there is none that may go.
    fn remove(&mut self, places: &[Place]) -> bool {
        let mut any = false;
        let words: Vec<Vec<Token>> = self.files.iter().map(|(_, t)| tokens(t)).collect();
        let may_go = only_impls(&words);
        for place in places {
            let Some(at) = self.files.iter().position(|(n, _)| *n == place.file) else { continue };
            let (file, change) = (&mut self.files[at].1, &mut self.changes[at]);
            if let Some((part, mut removed)) = removable(file, place, &may_go) {
                blank(file, part);
                removed.why = place.message.clone();
                change.removed.push(removed);
                any = true;
            }
        }
        self.note();
        any
    }
}

/// Words of an item that others may name. Without it, code that uses the copy might not build, or a value would quietly stop doing what it does
/// at its end.
const NEEDED: [&str; 12] = ["Drop", "pub", "mod", "use", "extern", "macro_rules", "struct", "enum", "union", "static", "trait", "include"];

/// The macros of a crate that write nothing but impls, as far as their rules show. Only a call of one of these may go.
pub fn only_impls(files: &[Vec<Token>]) -> Vec<String> {
    let rules = files.iter().flat_map(|items| {
        let starts = (0..items.len()).filter(|&i| says(items, i, &["macro_rules", "!"]) && i + 3 < items.len());
        starts.map(|i| (items[i + 2].text.as_str(), &items[i + 3..closing(items, i + 3)]))
    });
    let all: Vec<(&str, &[Token])> = rules.collect();
    // One that calls another of the crate's macros may write what that one does, unless that one writes no item at all, as one for an expression.
    let writes = |body: &[Token]| body.iter().any(|t| t.is_in(&NEEDED) || t.is_in(&["impl", "fn", "type", "const", "!"]));
    let may_write = |called: &Token| all.iter().any(|(name, body)| called.is(name) && writes(body));
    let calls = |body: &[Token], own: &str| body.windows(2).any(|t| t[1].is("!") && t[0].text != own && may_write(&t[0]));
    let is_fine = |(name, body): &(&str, &[Token])| body.iter().any(|t| t.is("impl")) && !body.iter().any(|t| t.is_in(&NEEDED)) && !calls(body, name);
    all.iter().filter(|(name, _)| all.iter().filter(|(other, _)| other == name).all(is_fine)).map(|(name, _)| name.to_string()).collect()
}

/// The method that a line is in.
fn method(from: &[char], line: usize, has_default: bool) -> Option<Part> {
    let (items, line_of) = (tokens(from), |offset: usize| from[..offset].iter().filter(|c| **c == '\n').count() + 1);
    let all: Vec<_> = functions(from).into_iter().filter_map(|f| Some((before(&items, items.iter().position(|t| t.start == f.start)?), f))).collect();
    // Rattle may name the line of an attribute, which comes before the method.
    let holds = |from: usize, to: usize| line_of(from) <= line && line <= line_of(to);
    let (start, one) = all.iter().rfind(|(_, f)| holds(f.start, f.end)).or_else(|| all.iter().find(|(start, f)| holds(*start, f.end)))?;
    Some((*start..one.end, Removed { line: line_of(one.start), words: one.name.clone(), has_default, why: String::new() }))
}

/// The least that can go for a place that Rattle can't read: a method, if its trait has a default for it or it has no trait, or the
/// `impl`, or a macro's call in place of an item.
pub fn removable(from: &[char], place: &Place, may_go: &[String]) -> Option<Part> {
    if place.message.starts_with("delete this override") {
        return method(from, place.line, true);
    }
    let (items, line) = (tokens(from), place.line);
    let line_of = |offset: usize| from[..offset].iter().filter(|c| **c == '\n').count() + 1;
    let mut i = 0;
    while i < items.len() {
        if items[i].is("#") {
            i = closing(&items, i) + 1; // an attribute, which goes with its item
            continue;
        }
        let end = body_or_end(&items, i)?;
        // A module's items are looked at one by one.
        if items[i..end].iter().any(|t| t.is("mod")) && items[end].is("{") || items[end].is("}") {
            i = end + 1;
            continue;
        }
        let mut last = if items[end].is("{") { closing(&items, end) } else { end };
        let is_function = items[i..end].iter().any(|t| t.is("fn")) && !items[i].is("macro_rules");
        let is_impl = items[i].is("impl") || says(&items, i, &["unsafe", "impl"]);
        let is_call = items[i..end].iter().position(|t| t.is("!")).filter(|_| !items[i].is("macro_rules") && !is_impl);
        let is_call = is_call.filter(|&n| items[i..i + n].iter().all(|t| t.is_word() || t.is("::")));
        if !is_impl
            && is_call.is_none()
            && items[end].is("{")
            && items[i..end].iter().any(|t| t.is_in(&["use", "const", "static"]))
            && !items[i..end].iter().any(|t| t.is_in(&["fn", "struct", "enum", "trait", "union"]))
        {
            while last < items.len() && !items[last].is(";") {
                last = if items[last].is("{") { closing(&items, last) } else { last } + 1;
            }
            last = last.min(items.len() - 1);
        }
        if line_of(items[last].end) >= line {
            let head = &items[i..end];
            let is_kept = head.iter().any(|t| t.is("Drop")) || is_impl && says(head, if items[i].is("unsafe") { 2 } else { 1 }, &["!"]);
            let is_kept = is_kept || is_call.is_some_and(|n| !may_go.contains(&items[i + n - 1].text) || items[i + n..last].iter().any(|t| t.is_in(&NEEDED)));
            let words = string(&from[items[i].start..items[end].start]).split_whitespace().collect::<Vec<_>>().join(" ");
            // `for` names a type after a trait. In `for<'a>` it doesn't.
            let has_trait = head.windows(2).any(|t| t[0].is("for") && !t[1].is("<"));
            if (is_impl && !has_trait || is_function && !is_impl && !head.iter().any(|t| t.is("trait")))
                && let Some(found) = method(from, line, false)
            {
                return Some(found);
            }
            let removed = Removed { line: line_of(items[i].start), words: format!("`{words}`"), has_default: false, why: String::new() };
            return ((is_impl || is_call.is_some()) && !is_kept).then(|| (before(&items, i)..items[last].end, removed));
        }
        i = last + 1;
    }
    None
}

/// How many functions have an answer about safety, how many of those are safe whatever else is, and how many have an answer about panics.
pub fn answers(report: &Report) -> (usize, usize, usize) {
    let count = |is: &dyn Fn(&str, &str) -> bool| report.functions.iter().filter(|v| is(v.safe, v.panics)).count();
    (count(&|safe, _| safe.starts_with("yes")), count(&|safe, _| safe == "yes"), count(&|safe, panics| safe != "unknown" && panics != "unknown"))
}

/// What `roxify` may do.
#[derive(Clone, Copy, Default)]
pub struct May {
    /// Take out what a check can do without, if that wins more functions than it takes.
    pub smaller: bool,
    /// Have Cargo run the build scripts first.
    pub scripts: bool,
}

/// Copy a crate that the project at `path` uses into its folder `roxified`, change it, and check both.
pub fn roxify(name: &str, path: &Path, build: &Build, may: May) -> Result<Made, Unavailable> {
    let no = |why: String| Unavailable(why);
    let project = krate::resolve(path);
    let project = if project.ends_with("Cargo.toml") { project.parent().unwrap_or(&project).to_path_buf() } else { project };
    let (found, _) = cargo::packages(&project.join("Cargo.toml"), &Default::default())?;
    let each = krate::named(found.get(1..).unwrap_or_default(), name, |f| &f.name)?;
    if each.near {
        return Err(no(format!("{} is in a folder of yours already, so you can change it there.", each.name)));
    }
    if each.unread.contains("it is a procedural macro") {
        return Err(no(format!(
            "{} is a procedural macro. It runs in the compiler, so a copy of it wouldn't help. Rox can copy a crate that uses it.",
            each.name
        )));
    }
    let about = std::fs::read_to_string(each.folder.join("Cargo.toml")).map_err(at(&each.folder))?;
    let read: toml::Table = about.parse().map_err(|error| no(format!("{}: {error}", each.name)))?;
    let licence = read.get("package").and_then(|p| p.get("license")).and_then(|l| l.as_str()).unwrap_or_default();
    if !is_open(licence) {
        let said = if licence.is_empty() { "names no licence".to_string() } else { format!("has the licence `{licence}`") };
        return Err(no(format!("{} {said}, so Rox can't tell that you may change it.", each.name)));
    }
    let short = each.name.split(' ').next().unwrap_or(name).to_string();
    let folder = project.join(FOLDER).join(&short);
    if folder.exists() {
        return Err(no(format!("{} is there already. Rox doesn't write over it, since you may have changed it.", folder.display())));
    }

    let of = krate::find_with(&project, &Visible::new(), may.scripts)?;
    let original = of.closure().into_iter().find(|c| c.name == each.name).ok_or_else(|| no(format!("Rox can't find the code of {}.", each.name)))?;
    let partial = project.join(FOLDER).join(format!(".{short}.{}", std::process::id()));
    let place = Workshop { project: &project, partial: &partial, each, original: &original, folder: &folder, whole: None };
    let done = improved(&place, build, may);
    let _ = std::fs::remove_dir_all(&partial);
    let (changes, before, now, unbuilt) = done?;
    Ok(Made { folder, changes, before, now, unbuilt, name: each.name.clone() })
}

/// Change a crate as far as that gains answers, try it with `rustc`, and put it in its place. Gives the changes, the reports before and after, and where `rustc` stopped a copy that Rattle could check more of.
fn improved(place: &Workshop, build: &Build, may: May) -> Result<(Vec<Change>, Report, Report, Option<Place>), Unavailable> {
    let no = |why: String| Unavailable(why);
    let original = place.original;
    let words: Vec<Vec<Token>> = original.files.iter().map(|(_, t)| tokens(t)).collect();
    let own: Vec<String> = words.iter().flat_map(|w| w.windows(2)).filter(|w| w[0].is("fn")).map(|w| w[1].text.clone()).collect();
    let first: Vec<(Text, Vec<usize>)> = original.files.iter().map(|(n, t)| (lenient(t, *n == original.root), vec![])).collect();
    let second = first.iter().map(|(t, _)| checked(t, &own)).collect();
    let draft = |texts: Vec<(Text, Vec<usize>)>| {
        let (files, changes) =
            original.files.iter().zip(texts).map(|((n, _), (t, lines))| ((n.clone(), t), Change { file: n.clone(), checked: lines, removed: vec![] })).unzip();
        let mut draft = Draft { files, changes };
        draft.note();
        draft
    };
    let (first, second) = (draft(first), draft(second));
    let job = |files: &[(String, Text)]| {
        let of = original.with_files(files);
        move |ask: &Build| check::check(of, ask, false, false)
    };
    let mut reports = rounds::run(vec![job(&original.files), job(&second.files)], build).into_iter();
    let (Some(before), Some(after)) = (reports.next(), reports.next()) else { return Err(no("Rox lost a report.".to_string())) };
    let (before, after) = (before?, after?);
    // Change only what gains something.
    // What stops the changed copy is what to remove, even if the changes alone gained nothing.
    let mut next = (second, after);
    let mut best = if answers(&next.1) > answers(&before) { next.clone() } else { (first.clone(), before.clone()) };
    for _ in 0..ROUNDS {
        // What stops the whole check goes first. A check can do without the rest, and whoever uses the crate may need it.
        let (refused, left_out) = (next.1.refused.clone(), next.1.left_out.clone());
        if !next.0.remove(&refused) && !(may.smaller && next.0.remove(&left_out)) {
            break;
        }
        next.1 = check::check(original.with_files(&next.0.files), build, false, false)?;
        let lost = best.1.functions.len().saturating_sub(next.1.functions.len());
        let (then, now) = (answers(&best.1), answers(&next.1));
        // What goes is of use to someone, so it has to win more functions than it takes.
        if now.0 > then.0 + lost.saturating_sub(next.0.overrides() - best.0.overrides()) {
            best = next.clone();
        }
    }
    let mut unbuilt = None;
    {
        // What `rustc` can't build is of no use, so what depends on something that went goes too.
        let mut is_changed = false;
        while best.0.changes.iter().any(Change::is_real) {
            let errors = place.errors(&best.0)?;
            if errors.is_empty() {
                break;
            }
            is_changed = true;
            if !best.0.remove(&errors) {
                unbuilt = errors.into_iter().next();
                best = (first.clone(), before.clone());
            }
        }
        if is_changed && best.0.changes.iter().any(Change::is_real) {
            best.1 = check::check(original.with_files(&best.0.files), build, false, false)?;
            if answers(&best.1) <= answers(&before) {
                best = (first, before.clone());
            }
        }
        place.finish(&best.0)?;
    }
    let (Draft { changes, .. }, now) = best;
    let changes: Vec<Change> = changes.into_iter().filter(Change::is_real).collect();
    Ok((changes, before, now, unbuilt))
}

fn write<'a>(from: &Path, to: &Path, files: impl Iterator<Item = &'a (String, Text)>, source: &Path, changes: &[Change]) -> Result<(), Unavailable> {
    let mut waiting = vec![PathBuf::new()];
    while let Some(below) = waiting.pop() {
        std::fs::create_dir_all(to.join(&below)).map_err(at(to))?;
        for entry in std::fs::read_dir(from.join(&below)).map_err(at(from))? {
            let entry = entry.map_err(at(from))?;
            let (path, kind) = (below.join(entry.file_name()), entry.file_type().map_err(at(from))?);
            if below.as_os_str().is_empty() && RECORDS.iter().any(|name| entry.file_name() == *name) {
                continue;
            }
            if kind.is_dir() {
                waiting.push(path);
            } else {
                std::fs::copy(from.join(&path), to.join(&path)).map(|_| ()).map_err(at(&path))?;
            }
        }
    }
    save_each(from, to, files, source)?;
    let about = to.join("Cargo.toml");
    let text = std::fs::read_to_string(&about).map_err(at(&about))?;
    save(&about, &with_records(&text))?;
    save(&to.join(RECORD), &record(changes, "the published crate"))
}

/// Write each file of a crate that is at `from` into the same place below `to`. `source` is the folder of the crate's root.
fn save_each<'a>(from: &Path, to: &Path, files: impl Iterator<Item = &'a (String, Text)>, source: &Path) -> Result<(), Unavailable> {
    let from = krate::resolve(from);
    for (name, made) in files {
        let place = krate::resolve(&source.join(name));
        let place = place.strip_prefix(&from).map_err(|_| Unavailable(format!("{name} is outside its crate's folder.")))?;
        save(&to.join(place), &string(made))?;
    }
    Ok(())
}

/// A Cargo.toml whose `include`, if it has one, names our records too. Otherwise a package made from the copy would lose them.
pub fn with_records(manifest: &str) -> String {
    let ours: String = [RECORD, ABOUT].map(|name| format!("\"/{name}\", ")).concat();
    let is_include = |line: &str| line.strip_prefix("include").is_some_and(|rest| rest.trim_start().starts_with('='));
    let lines = manifest.split_inclusive('\n');
    lines.map(|line| if is_include(line) && !line.contains(&ours) { line.replacen('[', &format!("[{ours}"), 1) } else { line.to_string() }).collect()
}

/// Write a text. The original may be one that can't be written to.
fn save(place: &Path, made: &str) -> Result<(), Unavailable> {
    let _ = std::fs::remove_file(place);
    std::fs::write(place, made).map_err(at(place))
}

fn record(changes: &[Change], of: &str) -> String {
    let mut made = format!("# A changed copy\n\n`rox roxify` made this from {of}, so that Rattle can check more of it. Its licence is that of the original.\n");
    let checked: Vec<_> = changes.iter().filter(|c| !c.checked.is_empty()).map(|c| format!("- `{}` line {}\n", c.file, numbers(&c.checked))).collect();
    if !checked.is_empty() {
        made.push_str("\nThese lines had an unchecked operation, and now have a checked one. Where the original has undefined behavior, this panics.\n\n");
        made.push_str(&checked.concat());
    }
    let gone = |has_default: bool| -> String {
        let each = |c: &Change| {
            c.removed.iter().filter(|r| r.has_default == has_default).map(|r| format!("- `{}` line {}: {}\n", c.file, r.line, r.words)).collect::<String>()
        };
        changes.iter().map(each).collect()
    };
    let (methods, removed) = (gone(true), gone(false));
    if !methods.is_empty() {
        made.push_str("\nThese methods are gone. Their traits have defaults for them, which can be slower.\n\n");
        made.push_str(&methods);
    }
    if !removed.is_empty() {
        made.push_str("\nThese are gone, because Rattle can't read them. A crate that needs one of them doesn't build with this copy.\n\n");
        made.push_str(&removed);
    }
    made + "\n`#![deny(..)]` is gone too, since Cargo doesn't hide the warnings of a copy. Add here what you change yourself.\n"
}

pub fn numbers(lines: &[usize]) -> String {
    lines.iter().map(|l| l.to_string()).collect::<Vec<_>>().join(", ")
}

/// Where Cargo builds while a repository is copied. It goes when the copy is done.
const TARGET: &str = "target";

/// The repository that a copy is of.
#[derive(Clone, Debug, PartialEq)]
pub struct Origin {
    /// Its address, without a name or password. Empty if it has none.
    pub url: String,
    pub commit: String,
    /// Whether files that Git follows were changed and not committed.
    pub is_changed: bool,
}

impl Origin {
    fn source(&self) -> String {
        format!("git+{}#{}", self.url, self.commit)
    }

    fn said(&self) -> String {
        let of = if self.url.is_empty() { "a repository".to_string() } else { self.url.clone() };
        format!("{of} at commit {}{}", self.commit, if self.is_changed { ", with changes that weren't committed" } else { "" })
    }
}

/// An address without what comes before an `@` in `https://name:password@host/..`.
pub fn without_secrets(url: &str) -> String {
    match url.split_once("://") {
        Some((scheme, rest)) if rest.split('/').next().is_some_and(|host| host.contains('@')) => {
            format!("{scheme}://{}", rest.split_once('@').map_or(rest, |(_, after)| after))
        }
        _ => url.to_string(),
    }
}

/// A crate of a repository's workspace, and what came of it: a copy, or why it stays as it was.
pub struct Member {
    pub name: String,
    /// Its folder in the repository.
    pub path: String,
    pub made: Result<Made, String>,
}

pub struct Repo {
    pub folder: PathBuf,
    pub origin: Origin,
    pub members: Vec<Member>,
}

/// An order in which each comes after all that it uses. `uses` has, for each, the indices of those. What uses itself in a circle comes last, as it was.
pub fn in_order(uses: &[Vec<usize>]) -> Vec<usize> {
    let mut found: Vec<usize> = vec![];
    while found.len() < uses.len() {
        let ready = (0..uses.len()).find(|i| !found.contains(i) && uses[*i].iter().all(|u| found.contains(u) || u == i));
        match ready {
            Some(next) => found.push(next),
            None => found.extend((0..uses.len()).filter(|i| !found.contains(i)).collect::<Vec<_>>()),
        }
    }
    found
}

fn git(folder: &Path, words: &[&str]) -> Option<Vec<u8>> {
    let done = Command::new("git").arg("-C").arg(folder).args(words).output().ok()?;
    done.status.success().then_some(done.stdout)
}

/// Copy a whole repository to `to`, and change each crate of its workspace there, where it lies. A crate comes after those that it
/// uses, so that it is checked against their copies. The crates name each other by their folders, so Cargo builds the copy as it is.
pub fn roxify_repo(from: &Path, to: &Path, build: &Build, may: May, tell: &dyn Fn(&Member)) -> Result<Repo, Unavailable> {
    let no = |why: String| Unavailable(why);
    let from = krate::resolve(from);
    if to.exists() {
        return Err(no(format!("{} is there already. Rox doesn't write over it.", to.display())));
    }
    let text = |out: Vec<u8>| String::from_utf8_lossy(&out).trim().to_string();
    let commit = git(&from, &["rev-parse", "HEAD"]).map(text).ok_or_else(|| no(format!("{} is no Git repository with a commit.", from.display())))?;
    let top = git(&from, &["rev-parse", "--show-toplevel"]).map(text).unwrap_or_default();
    if krate::resolve(Path::new(&top)) != from {
        return Err(no(format!("{} isn't the top folder of its repository, which is {top}.", from.display())));
    }
    if !from.join("Cargo.lock").exists() {
        return Err(no(format!("{} has no Cargo.lock, so Rox can't tell which versions it uses. Run `cargo generate-lockfile` there.", from.display())));
    }
    let origin = Origin {
        url: without_secrets(&git(&from, &["remote", "get-url", "origin"]).map(text).unwrap_or_default()),
        commit,
        is_changed: git(&from, &["status", "--porcelain", "--untracked-files=no"]).is_some_and(|out| !out.is_empty()),
    };
    let done = (|| {
        // Only what Git follows, so nothing that was built and nothing private that it ignores.
        let listed = git(&from, &["ls-files", "-z"]).ok_or_else(|| no("Git can't list the files.".to_string()))?;
        let names = String::from_utf8_lossy(&listed).split('\0').filter(|name| !name.is_empty()).map(String::from).collect::<Vec<_>>();
        for name in names.iter().map(String::as_str).chain(["Cargo.lock"]) {
            let (source, copy) = (from.join(name), to.join(name));
            if source.is_file() && !copy.exists() {
                std::fs::create_dir_all(copy.parent().unwrap_or(to)).map_err(at(&copy))?;
                std::fs::copy(&source, &copy).map_err(at(&source))?;
            }
        }
        let to = krate::resolve(to);
        let said = Command::new("cargo")
            .args(["metadata", "--no-deps", "--locked", "--offline", "--format-version=1"])
            .current_dir(&to)
            .env("RUSTUP_AUTO_INSTALL", "0")
            .output()
            .map_err(|_| no("`rox roxify` needs Cargo.".to_string()))?;
        if !said.status.success() {
            return Err(no(format!(
                "Cargo can't read the workspace without writing or downloading. Run `cargo fetch` in the repository first.\n{}",
                String::from_utf8_lossy(&said.stderr).trim()
            )));
        }
        let data: Value = serde_json::from_slice(&said.stdout).map_err(|error| no(error.to_string()))?;
        let packages: Vec<&Value> = data["packages"].as_array().into_iter().flatten().collect();
        let folder_of = |package: &Value| Path::new(package["manifest_path"].as_str().unwrap_or_default()).parent().map(krate::resolve).unwrap_or_default();
        let folders: Vec<PathBuf> = packages.iter().map(|p| folder_of(p)).collect();
        let uses: Vec<Vec<usize>> = packages
            .iter()
            .map(|package| {
                let needed = package["dependencies"].as_array().into_iter().flatten().filter(|d| d["kind"] != "dev");
                needed.filter_map(|d| folders.iter().position(|f| d["path"].as_str().is_some_and(|path| krate::resolve(Path::new(path)) == *f))).collect()
            })
            .collect();
        let mut members = vec![];
        for i in in_order(&uses) {
            let (package, folder) = (packages[i], &folders[i]);
            let kinds: Vec<&str> = package["targets"]
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|t| t["kind"].as_array().into_iter().flatten())
                .filter_map(Value::as_str)
                .collect();
            let licence = package["license"].as_str().unwrap_or_default();
            let made = if kinds.contains(&"proc-macro") {
                Err("it is a procedural macro, which runs in the compiler".to_string())
            } else if !kinds.iter().any(|kind| kind.ends_with("lib")) {
                Err("it has no library".to_string())
            } else if !is_open(licence) {
                Err(if licence.is_empty() {
                    "it names no licence".to_string()
                } else {
                    format!("it has the licence `{licence}`, and Rox can't tell that you may change it")
                })
            } else {
                member(&to, folder, &origin, build, may).map_err(|stop| stop.0)
            };
            let member = Member { name: package["name"].as_str().unwrap_or_default().to_string(), path: krate::relative(folder, &to), made };
            tell(&member);
            members.push(member);
        }
        let _ = std::fs::remove_dir_all(to.join(TARGET));
        save(&to.join(RECORD), &repo_record(&origin, &members))?;
        let about = json!({
            "format": "roxified-repo-1", "original": {"source": origin.source(), "changed": origin.is_changed},
            "rox": env!("CARGO_PKG_VERSION"), "rattle": grotto_prover::told("rattle"), "prover": grotto_prover::told("id"), "target": crate::conditions::TARGET,
            "crates": members.iter().map(|m| match &m.made {
                Ok(made) => json!({"name": m.name, "path": m.path, "changed": !made.changes.is_empty(), "before": answers(&made.before), "now": answers(&made.now), "functions": made.now.functions.len()}),
                Err(why) => json!({"name": m.name, "path": m.path, "changed": false, "why": why}),
            }).collect::<Vec<_>>(),
        });
        save(&to.join(ABOUT), &(serde_json::to_string_pretty(&about).map_err(|error| no(error.to_string()))? + "\n"))?;
        Ok(Repo { folder: to, origin: origin.clone(), members })
    })();
    if done.is_err() {
        let _ = std::fs::remove_dir_all(to);
    }
    done
}

/// One crate of a copied repository, changed where it lies.
fn member(repo: &Path, folder: &Path, origin: &Origin, build: &Build, may: May) -> Result<Made, Unavailable> {
    let (found, _) = cargo::packages(&folder.join("Cargo.toml"), &Default::default())?;
    let each = found.first().ok_or_else(|| Unavailable("Cargo said nothing about it.".to_string()))?;
    let original = krate::find_with(folder, &Visible::new(), may.scripts)?;
    let place = Workshop { project: repo, partial: repo, each, original: &original, folder, whole: Some((repo, origin)) };
    let (changes, before, now, unbuilt) = improved(&place, build, may)?;
    Ok(Made { folder: folder.to_path_buf(), changes, before, now, unbuilt, name: each.name.clone() })
}

/// What the copy of a repository is of, and what came of each crate.
fn repo_record(origin: &Origin, members: &[Member]) -> String {
    let mut made = format!(
        "# A changed copy of a repository\n\n`rox roxify --repo` made this from {}, so that Rattle can check more of it. Each licence is that of the original.\n\n\
         A crate changes only if that gains answers, and each changed crate has a ROXIFIED.md of its own. The numbers are functions with an answer about safety, of all that Rox lists.\n\n\
         | Crate | Functions | Before | Now | Changed |\n|---|---|---|---|---|\n",
        origin.said()
    );
    for (member, copy) in members.iter().filter_map(|m| Some((m, m.made.as_ref().ok()?))) {
        let (before, now) = (answers(&copy.before).0, answers(&copy.now).0);
        made += &format!("| `{}` | {} | {before} | {now} | {} |\n", member.path, copy.now.functions.len(), if copy.changes.is_empty() { "no" } else { "yes" });
    }
    let left: Vec<String> =
        members.iter().filter_map(|m| Some(format!("- `{}`: {}\n", m.path, m.made.as_ref().err()?.lines().next().unwrap_or_default()))).collect();
    if !left.is_empty() {
        made += &format!("\nThese stay as they were, with no answer:\n\n{}", left.concat());
    }
    made
}
