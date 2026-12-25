//! Find an input that makes a function panic, by running it.
//!
//! Rattle can say that a function may panic. An input shows that it does. We try small and extreme values on the
//! functions that may panic, in a private copy that the machine's own rustc builds. If none of them panics, we try random
//! ones, and make one that does as simple as we can (`examples/tape.rs`). Finding nothing proves nothing.
//!
//! This runs the author's code. So we leave out a crate that names files, the network, processes or foreign code,
//! or that has functions Rattle couldn't confirm. Where macOS offers a sandbox, the run can't write or connect either.

use crate::krate::Crate;
use crate::rattle::unique;
use crate::rules::{Structs, signature, signed, structs, unsigned};
use crate::scripts::SET;
use crate::source::{Function, Text, closing, get, string, tokens};
use serde::Serialize;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, mpsc};
use std::time::Duration;

const CASES: usize = 80; // for each function
const SECONDS: u64 = 3; // for each function, and again for its random inputs
const MEMORY: usize = 256; // megabytes
/// Goes into the copy as a module.
const TAPE: &str = include_str!("examples/tape.rs");
const OUTSIDE: [&str; 6] = ["fs", "net", "process", "env", "os", "thread"];
const SANDBOX: &str = "(version 1)(allow default)(deny network*)(deny file-write*)(allow file-write* (literal \"/dev/null\"))";

/// A call that panics, with the place and the message.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Example {
    pub call: String,
    pub file: String,
    pub line: usize,
    pub message: String,
}

/// What came of trying random inputs on a function with a rule that isn't proved.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Tested {
    /// The calls that returned, and for which the rule could be told to hold. None if one breaks it.
    pub held: Option<usize>,
    /// A call after which the rule doesn't hold.
    pub broken: Option<String>,
}

/// What a crate names that could reach beyond the program, or None.
pub fn outside(files: &[(String, Text)]) -> Option<String> {
    for (_, text) in files {
        let (items, mut importing) = (tokens(text), false);
        for i in 0..items.len() {
            let word = items[i].text.strip_prefix("r#").unwrap_or(&items[i].text);
            importing = word == "use" || importing && word != ";";
            let near = |mark: &str| i > 0 && items[i - 1].is(mark) || items.get(i + 1).is_some_and(|t| t.is(mark));
            if OUTSIDE.contains(&word) && (importing || near("::"))
                || word == "include" && near("!")
                || word == "extern" && !items.get(i + 1).is_some_and(|t| t.is("crate"))
                || word == "asm"
                || word == "global_asm"
            {
                return Some(word.to_string());
            }
        }
    }
    None
}

/// The fields of each struct that anyone could build, since all of them are public.
fn open_structs(files: &[(String, Text)]) -> Structs {
    let mut found = structs(files.iter().map(|(_, text)| text.as_slice()));
    for (_, text) in files {
        let items = tokens(text);
        for i in 0..items.len().saturating_sub(2) {
            if !items[i].is("struct") {
                continue;
            }
            let Some(fields) = get(&found, &items[i + 1].text) else { continue };
            let at = (i..items.len()).find(|&j| items[j].is_in(&["{", ";", "("])).unwrap_or(i);
            let public = items[at..closing(&items, at).max(at)].iter().filter(|t| t.is("pub")).count();
            if !items[at].is("{") || items[i + 2].is("<") || public != fields.len() {
                found.retain(|(name, _)| *name != items[i + 1].text);
            }
        }
    }
    found
}

/// Expressions of a type, the simplest first. None if we can't make one.
pub fn values(of: &str, fields: &Structs, depth: usize) -> Option<Vec<String>> {
    let of = of.replace("&mut ", "&mut~").replace(' ', "");
    let all = |found: &[&str]| Some(found.iter().map(|v| v.replace('T', &of)).collect());
    if unsigned(&of).is_some() {
        return all(&["0", "1", "2", "7", "T::MAX", "T::MAX - 1"]);
    }
    if signed(&of).is_some() {
        return all(&["0", "1", "-1", "2", "T::MAX", "T::MIN"]);
    }
    match of.as_str() {
        "f32" | "f64" => return all(&["0.0", "1.0", "-1.0", "T::MAX", "T::NAN"]),
        "bool" => return all(&["false", "true"]),
        "char" => return all(&["'a'", "'0'", "'é'"]),
        "&str" => return all(&["\"\"", "\"a\"", "\"é\"", "\"0\"", "\"a b\""]),
        "String" => return all(&["String::new()", "String::from(\"a\")", "String::from(\"é\")"]),
        "()" => return all(&["()"]),
        _ if depth > 2 => return None,
        _ => {}
    }
    if let Some(found) = re!(r"^(&(?:mut~)?)(.*)$").captures(&of) {
        let (sign, inner) = (found[1].replace('~', " "), &found[2]);
        if let Some(each) = inner.strip_prefix('[').and_then(|i| i.strip_suffix(']')).filter(|_| !inner.contains(';')) {
            return lists(each, fields, depth, &format!("{sign}["), "]");
        }
        let bracketed = |v: String| if v.contains(' ') && !v.contains('{') { format!("{sign}({v})") } else { format!("{sign}{v}") };
        return Some(values(inner, fields, depth)?.into_iter().map(bracketed).collect());
    }
    if let Some(found) = re!(r"^Vec<(.*)>$").captures(&of) {
        return lists(&found[1], fields, depth, "vec![", "]");
    }
    if let Some(found) = re!(r"^Option<(.*)>$").captures(&of) {
        let some = values(&found[1], fields, depth + 1)?.into_iter().take(4).map(|v| format!("Some({v})"));
        return Some(std::iter::once("None".to_string()).chain(some).collect());
    }
    if let Some(found) = re!(r"^\[(.*);(\d+)\]$").captures(&of) {
        let count = found[2].parse().ok().filter(|&n: &usize| n <= 32)?;
        return Some(values(&found[1], fields, depth + 1)?.into_iter().take(5).map(|v| format!("[{}]", vec![v; count].join(", "))).collect());
    }
    let fields_of = get(fields, &of)?;
    let parts = fields_of.iter().map(|(_, each)| values(each, fields, depth + 1)).collect::<Option<Vec<_>>>()?;
    let built = |case: Vec<String>| {
        let given: Vec<String> = fields_of.iter().zip(case).map(|((name, _), v)| format!("{name}: {v}")).collect();
        format!("{of} {{ {} }}", given.join(", "))
    };
    Some(simplest(&parts, 24).into_iter().map(built).collect())
}

/// Code that makes a value of a type from the tape `g`, and writes its text. It knows the types that `values` does.
fn maker(of: &str, fields: &Structs, depth: usize) -> Option<String> {
    let of = of.replace("&mut ", "&mut~").replace(' ', "");
    let each = |inner: &str| Some(format!("&mut |g: &mut crate::rox_tape::Tape| {}", maker(inner, fields, depth + 1)?));
    if unsigned(&of).is_some() || signed(&of).is_some() {
        return Some(format!("g.whole::<{of}>()"));
    }
    match of.as_str() {
        "f32" | "f64" => return Some(format!("(g.float(\"{of}\") as {of})")),
        "bool" | "char" => return Some(format!("g.{of}()")),
        "&str" => return Some("crate::rox_tape::leak(g.str()).as_str()".to_string()),
        "String" => return Some("{ g.text(\"String::from(\"); let made = g.str(); g.text(\")\"); made }".to_string()),
        "()" => return Some("g.text(\"()\")".to_string()),
        _ if depth > 2 => return None,
        _ => {}
    }
    if let Some(found) = re!(r"^(&(?:mut~)?)(.*)$").captures(&of) {
        let (sign, inner) = (found[1].replace('~', " "), &found[2]);
        let lent = if sign == "&" { "&*" } else { "" };
        if let Some(item) = inner.strip_prefix('[').and_then(|i| i.strip_suffix(']')).filter(|_| !inner.contains(';')) {
            let list = each(item)?;
            return Some(format!("{{ g.text(\"{sign}[\"); let made = g.list({list}); g.text(\"]\"); {lent}crate::rox_tape::leak_list(made) }}"));
        }
        return Some(format!("{{ g.text(\"{sign}\"); let made = {}; {lent}crate::rox_tape::leak(made) }}", maker(inner, fields, depth)?));
    }
    if let Some(found) = re!(r"^Vec<(.*)>$").captures(&of) {
        return Some(format!("{{ g.text(\"vec![\"); let made = g.list({}); g.text(\"]\"); made }}", each(&found[1])?));
    }
    if let Some(found) = re!(r"^Option<(.*)>$").captures(&of) {
        return Some(format!("g.option({})", each(&found[1])?));
    }
    if let Some(found) = re!(r"^\[(.*);(\d+)\]$").captures(&of) {
        let count = found[2].parse().ok().filter(|&n: &usize| n <= 32)?;
        return Some(format!("g.array::<_, {count}>({})", each(&found[1])?));
    }
    let (mut made, mut built) = (String::new(), String::new());
    for (i, (name, each)) in get(fields, &of)?.iter().enumerate() {
        made += &format!("g.text(\"{}{name}: \"); let made{i} = {}; ", if i > 0 { ", " } else { "" }, maker(each, fields, depth + 1)?);
        built += &format!("{name}: made{i}, ");
    }
    Some(format!("{{ g.text(\"{of} {{ \"); {made}g.text(\" }}\"); {of} {{ {built} }} }}"))
}

/// Code that makes a value from the tape for each parameter, with a name that starts like this. None if we can't make one of them.
fn given(start: &str, parameters: &[(String, String)], fields: &Structs) -> Option<String> {
    let each = |(i, (name, of)): (usize, &(String, String))| {
        Some(format!("{}let {start}_{name} = {}; ", if i > 0 { "g.text(\", \"); " } else { "" }, maker(of, fields, 0)?))
    };
    parameters.iter().enumerate().map(each).collect()
}

/// Code that calls a function with values from the tape.
fn random_call(name: &str, parameters: &[(String, String)], fields: &Structs) -> Option<String> {
    let names: Vec<String> = parameters.iter().map(|(name, _)| format!("new_{name}")).collect();
    Some(format!("g.text(\"{name}(\"); {}g.text(\")\"); g.ready(); let _ = {name}({});", given("new", parameters, fields)?, names.join(", ")))
}

/// The same, and then see whether a rule holds. A call that panics says nothing about it.
fn random_test(name: &str, parameters: &[(String, String)], rule: &str, fields: &Structs) -> Option<String> {
    let lent = |(name, of): &(String, String)| if of.starts_with("&mut ") { format!("&mut *new_{name}") } else { format!("new_{name}") };
    let names: Vec<String> = parameters.iter().map(lent).collect();
    let (new, old) = (given("new", parameters, fields)?, given("old", parameters, fields)?);
    let call = format!("std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {name}({})))", names.join(", "));
    Some(format!("g.text(\"{name}(\"); {new}g.text(\")\"); g.again(); {old}if let Ok(rox_result) = {call} {{ g.holds({rule}); }}"))
}

/// A function's parameters, `self` first, each with a name that can be part of another.
fn parameters_of(text: &[char], function: &Function) -> Vec<(String, String)> {
    let (own, rest): (Vec<_>, Vec<_>) = signature(text, function).0.into_iter().partition(|(name, _)| name == "self");
    let plain = |name: &str| !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_');
    own.into_iter().chain(rest).enumerate().map(|(i, (name, of))| (if plain(&name) { name } else { format!("rox{i}") }, of)).collect()
}

fn lists(of: &str, fields: &Structs, depth: usize, open: &str, close: &str) -> Option<Vec<String>> {
    let found = values(of, fields, depth + 1)?;
    let n = found.len();
    let twice = |i: Option<usize>| i.map_or(vec![], |i| vec![found[i].clone(); 2]);
    // A sort that forgets one half of its list needs four elements to go wrong, so two longer lists come last: one falling, one rising.
    let mixed =
        |len: usize, is_falling: bool| -> Vec<String> { (0..len.min(n * len)).map(|i| found[if is_falling { len - 1 - i } else { i } % n].clone()).collect() };
    let choices = [
        vec![],
        found[..n.min(1)].to_vec(),
        found[n.min(1)..n.min(2)].to_vec(),
        found[..n.min(3)].to_vec(),
        twice(n.checked_sub(2)),
        twice(n.checked_sub(1)),
        mixed(4, true),
        mixed(5, false),
    ];
    let mut said: Vec<String> = vec![];
    for items in choices {
        let one = format!("{open}{}{close}", items.join(", "));
        if !said.contains(&one) {
            said.push(one);
        }
    }
    Some(said)
}

/// Some of the ways to choose one from each list, those near the front of each list first.
pub fn simplest(choices: &[Vec<String>], limit: usize) -> Vec<Vec<String>> {
    let sizes: Vec<usize> = choices.iter().map(|c| c.len().min(8)).collect();
    let pick = |at: &[usize]| at.iter().zip(choices).map(|(&i, c)| c[i].clone()).collect();
    if choices.len() > 5 {
        return (0..8).map(|i| pick(&sizes.iter().map(|n| i.min(n - 1)).collect::<Vec<_>>())).collect();
    }
    let mut all: Vec<Vec<usize>> = vec![vec![]];
    for n in sizes {
        all = all.into_iter().flat_map(|at| (0..n).map(move |i| [at.as_slice(), &[i]].concat())).collect();
    }
    all.sort_by_key(|at| (at.iter().sum::<usize>(), at.clone()));
    all.iter().take(limit).map(|at| pick(at)).collect()
}

/// A loop that keeps growing stops at a limit, and not when the machine is full. Kept on one line, so no line moves.
fn limit() -> String {
    "mod rox_limit { extern crate std; use self::std::{alloc::{GlobalAlloc, Layout, System}, sync::atomic::{AtomicUsize, Ordering::Relaxed}}; \
     struct Limit; static USED: AtomicUsize = AtomicUsize::new(0); #[global_allocator] static LIMIT: Limit = Limit; \
     unsafe impl GlobalAlloc for Limit { unsafe fn alloc(&self, l: Layout) -> *mut u8 { unsafe { \
     if USED.fetch_add(l.size(), Relaxed).saturating_add(l.size()) > BYTES { USED.fetch_sub(l.size(), Relaxed); return std::ptr::null_mut(); } \
     System.alloc(l) } } unsafe fn dealloc(&self, p: *mut u8, l: Layout) { unsafe { USED.fetch_sub(l.size(), Relaxed); System.dealloc(p, l) } } } }\n"
        .replace("BYTES", &(MEMORY << 20).to_string())
}

/// A test that says which call panics, and where: the first of the calls, or a random one that is then made simpler.
fn test(name: &str, tried: &Tried, mark: &str) -> String {
    let tries: Vec<String> = match tried {
        Tried::Calls(calls) => calls.iter().enumerate().map(|(i, call)| format!("if tried({i}, &|| {{ let _ = {call}; }}) {{ return; }}")).collect(),
        Tried::Random(code) => vec![format!("crate::rox_tape::search(\"{mark}\", &AT, &|g: &mut crate::rox_tape::Tape| {{ {code} }});")],
    };
    let form = r#"
#[test] fn NAME() { extern crate std;
static AT: std::sync::Mutex<std::string::String> = std::sync::Mutex::new(std::string::String::new());
std::panic::set_hook(std::boxed::Box::new(|info| { let at = info.location().unwrap(); let mut said = std::string::ToString::to_string(info);
said = said.lines().skip(1).collect::<std::vec::Vec<_>>().join(" "); *AT.lock().unwrap() = std::format!("{}\t{}\t{}", at.file(), at.line(), said); }));
fn tried(i: usize, call: &dyn std::ops::Fn()) -> bool { let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(call)).is_err();
if failed { std::println!("\nMARK\t{}\t{}", i, AT.lock().unwrap()); } failed }
TRIES }
"#;
    form.replace("NAME", name).replace("MARK", mark).replace("TRIES", &tries.join(" "))
}

/// A folder that goes when this does.
struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The author's code that runs now, so that `stop` can end it.
static RUNNING: Mutex<Vec<u32>> = Mutex::new(vec![]);

fn running() -> std::sync::MutexGuard<'static, Vec<u32>> {
    RUNNING.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn stop() {
    for id in running().iter() {
        let _ = Command::new("kill").args(["-9", &id.to_string()]).status();
    }
}

/// What a program writes to one pipe, up to a number of bytes, and whether it ended well. It is stopped when time is up.
fn limited(command: &mut Command, pipe: fn(&mut Child) -> Option<Box<dyn Read + Send>>, seconds: u64, bytes: u64) -> Option<(bool, String)> {
    let mut child = command.stdin(Stdio::null()).spawn().ok()?;
    let (id, from) = (child.id(), pipe(&mut child));
    running().push(id);
    let child = Mutex::new(child);
    let end = || child.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let (done, wait) = mpsc::channel::<()>();
    let mut out = vec![];
    let late = std::thread::scope(|scope| {
        let timer = scope.spawn(move || {
            let late = wait.recv_timeout(Duration::from_secs(seconds)) == Err(mpsc::RecvTimeoutError::Timeout);
            if late {
                let _ = end().kill();
            }
            late
        });
        // The author's code may print without end, so we read only so much.
        let full = from.is_some_and(|from| from.take(bytes).read_to_end(&mut out).is_ok()) && out.len() as u64 >= bytes;
        if full {
            let _ = end().kill();
        }
        drop(done);
        timer.join().unwrap_or(true)
    });
    let ended = end().wait();
    running().retain(|i| *i != id);
    Some((!late && ended.is_ok_and(|status| status.success()), String::from_utf8_lossy(&out).into_owned()))
}

enum Tried {
    Calls(Vec<String>),
    /// Code that makes a call from a tape.
    Random(String),
}

/// A test for one of the wanted functions.
struct Try {
    key: usize,
    file: String,
    test: String,
    tried: Tried,
}

/// Why this crate can't be run here, if so.
fn refusal(files: &[(String, Text)]) -> Option<String> {
    if Command::new("rustc").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_err() {
        return Some("Rox looks for examples with rustc, which isn't installed.".to_string());
    }
    outside(files).map(|word| format!("Rox didn't run this crate to look for examples, because it uses `{word}`."))
}

/// `files` is the crate's text without tests, and `wanted` has a key, the file and the function for each.
///
/// Gives the example for each key that panicked, and a note if nothing could be tried.
pub fn find(of: &Crate, files: &[(String, Text)], wanted: &[(usize, &str, &Function)]) -> (Vec<(usize, Example)>, String) {
    if let Some(why) = refusal(files) {
        return (vec![], why);
    }
    let (fields, mut tests) = (open_structs(files), vec![]);
    for (key, name, function) in wanted {
        let Some(text) = get(files, name).filter(|_| !function.generic && !function.rattle.is_empty()) else { continue };
        let parameters = parameters_of(text, function);
        let Some(choices) = parameters.iter().map(|(_, of)| values(of, &fields, 0)).collect::<Option<Vec<_>>>() else { continue };
        let calls = simplest(&choices, CASES).iter().map(|case| format!("{}({})", function.name, case.join(", "))).collect();
        let random = random_call(&function.name, &parameters, &fields).filter(|_| !parameters.is_empty()).map(Tried::Random);
        for tried in std::iter::once(Tried::Calls(calls)).chain(random) {
            tests.push(Try { key: *key, file: name.to_string(), test: format!("rox_try_{}", tests.len()), tried });
        }
    }
    let (found, note) = run_all(of, files, tests);
    (found.into_iter().filter(|(_, example)| !example.call.is_empty()).collect(), note)
}

/// Look for a call that breaks a rule. `wanted` has a key, the file, the function and the rule's test for each.
///
/// Gives what came of it for each key with a rule that could be tested.
pub fn test_rules(of: &Crate, files: &[(String, Text)], wanted: &[(usize, &str, &Function, &str)]) -> (Vec<(usize, Tested)>, String) {
    if let Some(why) = refusal(files) {
        return (vec![], why);
    }
    let (fields, mut tests) = (open_structs(files), vec![]);
    for (key, name, function, rule) in wanted {
        let Some(text) = get(files, name).filter(|_| !function.generic && !function.rattle.is_empty() && !rule.is_empty()) else { continue };
        let parameters = parameters_of(text, function);
        let Some(code) = random_test(&function.name, &parameters, rule, &fields).filter(|_| !parameters.is_empty()) else { continue };
        tests.push(Try { key: *key, file: name.to_string(), test: format!("rox_try_{}", tests.len()), tried: Tried::Random(code) });
    }
    let (found, note) = run_all(of, files, tests);
    let told = |(key, example): (usize, Example)| match example {
        Example { call, .. } if !call.is_empty() => Some((key, Tested { held: None, broken: Some(call) })),
        Example { line: 0, .. } => None,
        Example { line: held, .. } => Some((key, Tested { held: Some(held), broken: None })),
    };
    (found.into_iter().filter_map(told).collect(), note)
}

/// Build and run the tests. Gives what the first one to say something said for each key, with no call if it found nothing.
fn run_all(of: &Crate, files: &[(String, Text)], mut tests: Vec<Try>) -> (Vec<(usize, Example)>, String) {
    let mark = unique();
    let folder = Folder(std::env::temp_dir().join(format!("rox-{mark}")));
    let had_some = !tests.is_empty();
    let Some(program) = compile(of, files, &mut tests, &mark, &folder.0) else {
        return (vec![], if had_some { "Rox couldn't build this crate with rustc to look for examples.".to_string() } else { String::new() });
    };
    let each_function: Vec<&[Try]> = tests.chunk_by(|a, b| a.key == b.key).collect();
    let (next, found) = (AtomicUsize::new(0), Mutex::new(vec![]));
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                while let Some(tests) = each_function.get(next.fetch_add(1, Relaxed)) {
                    if let Some(example) = tests.iter().find_map(|each| attempt(each, of, &program, &mark, &folder.0)) {
                        found.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push((tests[0].key, example));
                    }
                }
            });
        }
    });
    (found.into_inner().unwrap_or_default(), String::new())
}

fn attempt(each: &Try, of: &Crate, program: &Path, mark: &str, folder: &Path) -> Option<Example> {
    let guard = Path::new("/usr/bin/sandbox-exec");
    let mut command = Command::new(if guard.exists() { guard } else { program });
    if guard.exists() {
        command.args(["-p", SANDBOX]).arg(program);
    }
    command.args(["--nocapture", "--test-threads=1", "--exact", &(module(&each.file, &of.root) + &each.test)]);
    command.current_dir(folder).env_clear().stdout(Stdio::piped()).stderr(Stdio::null());
    let (_, out) = limited(&mut command, |child| child.stdout.take().map(|o| Box::new(o) as _), SECONDS, 1 << 20)?;
    // The last one is the simplest.
    let line = out.lines().filter_map(|line| line.strip_prefix(mark)?.strip_prefix('\t')).next_back()?;
    let found = re!(r"^([^\t]*)\t([^\t]*)\t(\d+)\t(.*)$").captures(line)?;
    let call = match &each.tried {
        Tried::Calls(calls) => calls.get(found[1].parse::<usize>().ok()?)?.clone(),
        Tried::Random(_) => found[1].strip_prefix('=')?.to_string(),
    };
    let own = Path::new(&found[2]).strip_prefix(folder).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let line = if own.is_empty() && !call.is_empty() { 0 } else { found[3].parse().ok()? };
    Some(Example { call, file: own, line, message: found[4].to_string() })
}

/// The module that a file is, as rustc's tests name it.
fn module(name: &str, root: &str) -> String {
    if name == root {
        return String::new();
    }
    let stem = name.strip_suffix(".rs").unwrap_or(name);
    stem.strip_suffix("/mod").unwrap_or(stem).replace('/', "::") + "::"
}

/// Build the crate with its tests, leaving out each test that doesn't compile. Gives the program, or None.
fn compile(of: &Crate, files: &[(String, Text)], tests: &mut Vec<Try>, mark: &str, folder: &Path) -> Option<PathBuf> {
    let program = folder.join("tried");
    for _ in 0..4 {
        if tests.is_empty() {
            return None;
        }
        let mut lines = vec![];
        for (name, text) in files {
            let mut text = string(text).trim_end_matches('\n').to_string() + "\n";
            if *name == of.root {
                text += &format!("{}mod rox_tape {{\n{TAPE}}}\n", limit());
            }
            for each in tests.iter().filter(|t| t.file == *name) {
                let start = text.matches('\n').count() + 1;
                text += &test(&each.test, &each.tried, mark);
                lines.push((each.test.clone(), folder.join(name), start, text.matches('\n').count() + 1));
            }
            let path = folder.join(name);
            std::fs::create_dir_all(path.parent()?).ok()?;
            std::fs::write(path, text).ok()?;
        }
        let mut command = Command::new("rustc");
        command.args(["--test", "--edition", &of.edition, "--cap-lints=allow", "--error-format=json", "-Coverflow-checks=on"]);
        command.args(["-Cdebug-assertions=on", "-Cdebuginfo=0"]);
        for feature in &of.features {
            command.args(["--cfg", &feature.strip_prefix(SET).map_or_else(|| format!("feature=\"{feature}\""), str::to_string)]);
        }
        command.arg("-o").arg(&program).arg(folder.join(&of.root)).stdout(Stdio::null()).stderr(Stdio::piped());
        let (worked, said) = limited(&mut command, |child| child.stderr.take().map(|e| Box::new(e) as _), 120, 1 << 30)?;
        if worked {
            return Some(program);
        }
        let mut wrong = vec![];
        for line in said.lines().filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok()) {
            for span in line["spans"].as_array().into_iter().flatten() {
                let (file, at) = (Path::new(span["file_name"].as_str().unwrap_or_default()), span["line_start"].as_u64().unwrap_or(0) as usize);
                wrong.extend(lines.iter().filter(|(_, path, start, end)| path == file && *start <= at && at <= *end).map(|(test, ..)| test.clone()));
            }
        }
        if wrong.is_empty() {
            return None;
        }
        tests.retain(|t| !wrong.contains(&t.test));
    }
    None
}
