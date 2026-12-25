//! For work on Rox: whether `rustc` takes what is left of a crate when one that it uses has no verdict. No prover is needed.
//!
//!     leaves PROJECT LOG [CRATE] > leaves.jsonl
//!
//! LOG holds each `rustc` command of a build of the project for Linux, as `log-rustc.sh` notes them.
//!
//! Where `rustc` takes what is left, we also ask whether it means the same: `rustc` writes out each function with every
//! call resolved, and a function that stays has to read the same as in the whole crate. Else the line says `differs`.
use rox::krate::Crate;
use rox::source::{Function, Text, functions, string};
use rox::without::{Lost, without_from};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

struct Built {
    env: Vec<(String, String)>,
    args: Vec<String>,
}

fn read(log: &Path) -> BTreeMap<PathBuf, Built> {
    let mut found = BTreeMap::new();
    for entry in std::fs::read_dir(log).unwrap() {
        let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
        let Some((env, args)) = text.split_once("\n--\n") else { continue };
        let args: Vec<String> = args.lines().map(String::from).collect();
        let env: Vec<(String, String)> = env.lines().filter_map(|l| l.split_once('=')).map(|(a, b)| (a.to_string(), b.to_string())).collect();
        let is_library = args.windows(2).any(|w| w[0] == "--crate-type" && w[1].contains("lib")) && args.iter().any(|a| a.contains("linux-gnu"));
        let folder = env.iter().find(|(name, _)| name == "CARGO_MANIFEST_DIR").map(|(_, at)| PathBuf::from(at));
        if let Some(folder) = folder.filter(|_| is_library) {
            found.insert(folder, Built { env, args });
        }
    }
    found
}

/// A constant needs a body that is set aside, which panics here. That says nothing about Rox.
const BY_CONSTANT: &str = "a constant needs a body that is set aside";
const LATE: &str = "rustc took over 240 seconds";

/// What `rustc` makes of each function, with every call resolved, by its header. Or its first error, if it doesn't take these files.
/// Nothing if it can't resolve them, as when the crates that this one uses were only checked and not built.
fn resolved(package: &Path, built: &Built, files: &[(String, String)], gone: &str, work: &Path) -> Result<Resolved, String> {
    run(package, built, files, gone, work, false)?;
    // The folder of the work is in each impl's name.
    let said = run(package, built, files, gone, work, true).unwrap_or_default().replace(&*work.to_string_lossy(), "");
    // To look into a difference: LEAVES_KEEP names a folder for what `rustc` wrote.
    if let Some(keep) = std::env::var_os("LEAVES_KEEP") {
        let name = format!("{}-{}.mir", package.file_name().unwrap_or_default().to_string_lossy(), if gone.is_empty() { "whole" } else { gone });
        let _ = std::fs::write(Path::new(&keep).join(name), &said);
    }
    Ok(each_function(&said))
}

/// A macro can write several impls at one place, and those have the same header. So each header has all of its bodies.
type Resolved = BTreeMap<String, Vec<String>>;

/// The functions in what `rustc` wrote, without the numbers that it gives to constants, which shift when something goes.
fn each_function(text: &str) -> Resolved {
    let (mut found, mut header) = (Resolved::new(), None::<String>);
    let numbered = regex::Regex::new(r"alloc\d+|DefId\(\d+:\d+ ~|\(#\d+\)").unwrap();
    for line in text.lines() {
        match &header {
            None if line.ends_with(" {") && !line.starts_with([' ', '/']) && !line.starts_with("alloc") => {
                found.entry(line.to_string()).or_default().push(String::new());
                header = Some(line.to_string());
            }
            Some(_) if line == "}" => header = None,
            Some(of) => *found.get_mut(of).and_then(|all| all.last_mut()).unwrap() += &(numbered.replace_all(line, "N").into_owned() + "\n"),
            None => {}
        }
    }
    found
}

/// A body that was set aside only panics.
fn is_set_aside(body: &str) -> bool {
    let mut calls = body
        .lines()
        .filter(|l| (l.contains(") -> [") || l.contains(") -> unwind")) && !l.trim_start().starts_with("drop(") && !l.trim_start().starts_with("assert("));
    body.contains("panic") && calls.all(|l| l.contains("panic"))
}

/// The functions that stay and read otherwise than in the whole crate, each with the first line that differs. And how many
/// read the same but for the path to a name: `rustc` writes the shortest path that it finds, and that can change when a crate goes.
fn differing(whole: &Resolved, left: &Resolved) -> (Vec<String>, usize) {
    // Nor does a place in a file count: on a long line that a macro wrote, the columns shift when something goes.
    let path = regex::Regex::new(r"(?:[A-Za-z_][A-Za-z0-9_]*::)+|:\d+:\d+: \d+:\d+").unwrap();
    let short = |text: &str| path.replace_all(text, "").into_owned();
    let mut by_short: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (header, bodies) in whole {
        by_short.entry(short(header)).or_default().extend(bodies.iter().cloned());
    }
    let (mut found, mut renamed) = (vec![], 0);
    let each = left.iter().flat_map(|(header, bodies)| bodies.iter().map(move |body| (header, body)));
    for (header, body) in each.filter(|(_, body)| !is_set_aside(body)) {
        match by_short.get(&short(header)) {
            Some(before) if before.contains(body) => {}
            Some(before) if before.iter().any(|b| short(b) == short(body)) => renamed += 1,
            // The body of an `async fn` that was set aside: it only panics, among what every such body does.
            Some(before) if header.contains("{closure#") && body.contains("panic") && before.iter().any(|b| body.len() < b.len()) => {}
            Some(before) => {
                // Of several, show the one that agrees longest.
                let same = |b: &&String| b.lines().zip(body.lines()).take_while(|(a, b)| short(a) == short(b)).count();
                let before = before.iter().max_by_key(same).unwrap();
                let at = before.lines().zip(body.lines()).find(|(a, b)| short(a) != short(b));
                let (a, b) = at.unwrap_or(("", "another length"));
                found.push(format!("{header}\n  whole: {}\n  left:  {}", a.trim(), b.trim()));
            }
            None => found.push(format!("{header}\n  not in the whole crate")),
        }
    }
    (found, renamed)
}

/// What `rustc` prints, or its first error. If asked, it prints each function with every call resolved, and builds nothing.
fn run(package: &Path, built: &Built, files: &[(String, String)], gone: &str, work: &Path, is_resolving: bool) -> Result<String, String> {
    let _ = std::fs::remove_dir_all(work);
    let root = built.args.iter().find(|a| a.ends_with(".rs")).ok_or("no root file")?;
    let place = Path::new(root).parent().unwrap().strip_prefix(package).unwrap_or(Path::new("src"));
    std::fs::create_dir_all(work.join(place)).unwrap();
    if place != Path::new("") {
        for entry in std::fs::read_dir(package).unwrap().map(Result::unwrap).filter(|e| Some(e.file_name().as_os_str()) != place.iter().next()) {
            let _ = std::os::unix::fs::symlink(entry.path(), work.join(entry.file_name()));
        }
    }
    std::fs::create_dir_all(work.join("out")).unwrap();
    for (name, text) in files {
        let to = work.join(place).join(name);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::write(to, text).unwrap();
    }
    let (mut args, mut skip) = (vec![], false);
    for (i, arg) in built.args.iter().enumerate() {
        let next = built.args.get(i + 1);
        if std::mem::take(&mut skip) || arg.starts_with("--json") || arg.starts_with("--error-format") {
            continue;
        }
        if arg == "--extern" && next.is_some_and(|n| n.split('=').next().unwrap().rsplit(':').next() == Some(gone)) || arg == "--out-dir" {
            skip = true;
            continue;
        }
        args.push(if arg == root { work.join(place).join(Path::new(root).file_name().unwrap()).to_string_lossy().into_owned() } else { arg.clone() });
    }
    args.extend(["--out-dir".into(), work.join("out").to_string_lossy().into_owned(), "--error-format=short".into(), "--cap-lints=allow".into()]);
    if is_resolving {
        // rustc adds its checks of pointers only if some crate at hand has a panic handler. A `no_std` crate can lose the one
        // crate that brought `std`, and its functions would then differ only by those checks. So neither build gets them.
        args.extend(["-Zunpretty=mir", "-Zmir-opt-level=0", "-Ztrim-diagnostic-paths=no", "-Zub-checks=no"].map(String::from));
    }
    let run = Command::new("perl")
        .args(["-e", "alarm 240; exec @ARGV", "rustc"])
        .args(args)
        .envs(is_resolving.then_some(("RUSTC_BOOTSTRAP", "1")))
        .envs(built.env.clone())
        .env_remove("CARGO_MAKEFLAGS")
        .current_dir(package)
        .output()
        .unwrap();
    if run.status.success() {
        return Ok(String::from_utf8_lossy(&run.stdout).into_owned());
    }
    let said = String::from_utf8_lossy(&run.stderr);
    let errors = said.lines().filter(|l| l.contains(": error"));
    if errors.clone().count() > 0 && errors.clone().all(|l| l.contains("error[E0080]")) {
        return Err(BY_CONSTANT.to_string());
    }
    if run.status.code().is_none() {
        return Err(LATE.to_string());
    }
    let first: Vec<&str> = said.lines().filter(|l| l.contains("error")).collect();
    Err(first.join("\n").replace(&*work.to_string_lossy(), ""))
}

type Used = (String, Arc<Crate>);
type Spot = (String, usize);
/// The files of a crate with each `cfg` settled, and the functions in them.
type Ready = (Vec<(String, Text)>, Vec<Vec<Function>>, Resolved);

/// The text without the cuts, and with `panic!()` for each body that is set aside. Every line stays where it was.
fn left(text: &Text, functions: &[Function], asides: &BTreeSet<usize>, cuts: &[(usize, usize)]) -> String {
    let mut made = text.clone();
    let hide = |made: &mut Text, start: usize, end: usize| made[start..end].iter_mut().filter(|c| **c != '\n').for_each(|c| *c = ' ');
    for &(start, end) in cuts {
        hide(&mut made, start, end);
    }
    let mut bodies: Vec<(usize, usize)> = vec![];
    for each in functions.iter().filter(|f| asides.contains(&f.name_at) && made[f.body] == '{') {
        if !bodies.iter().any(|(start, end)| *start <= each.body && each.body < *end) {
            bodies.push((each.body + 1, each.end - 1));
        }
    }
    bodies.sort_unstable();
    for (start, end) in bodies.into_iter().rev() {
        hide(&mut made, start, end);
        made.splice(start..start, " panic!() ".chars());
    }
    string(&made)
}

/// The places in what `rustc` says, each as a file and an offset.
fn spots(said: &str, files: &[(String, Text)]) -> Vec<Spot> {
    let one = |line: &str| {
        let mut parts = line.trim_start_matches('/').splitn(4, ':');
        let (path, line, column) = (parts.next()?, parts.next()?.parse::<usize>().ok()?, parts.next()?.parse::<usize>().ok()?);
        // `de/key.rs`, and not a `key.rs` that comes first.
        let (name, text) = files.iter().filter(|(name, _)| Path::new(path).ends_with(name)).max_by_key(|(name, _)| name.len())?;
        let start = text.iter().enumerate().filter(|(_, c)| **c == '\n').nth(line.checked_sub(2)?).map(|(i, _)| i + 1)?;
        Some((name.clone(), (start + column - 1).min(text.len() - 1)))
    };
    said.lines().filter(|l| l.contains(": error")).filter_map(one).collect()
}

/// The command that built a crate. The folder of a crate is that of its root file.
fn of<'a>(built: &'a BTreeMap<PathBuf, Built>, each: &Crate) -> Option<(&'a Path, &'a Built)> {
    let at = each.folder.ancestors().find_map(|at| built.get_key_value(at))?;
    Some((at.0, at.1))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let top = rox::krate::find(Path::new(&args[0]), &Default::default()).unwrap_or_else(|e| panic!("{}", e.0));
    let built = read(Path::new(&args[1]));
    let all: Vec<Arc<Crate>> = top.closure().into_iter().filter(|c| of(&built, c).is_some() && !c.root.is_empty()).collect();
    let all: Vec<_> = all.into_iter().filter(|c| args.get(2).is_none_or(|only| c.name.split(' ').next() == Some(only))).collect();
    eprintln!("{} crates, {} built, {} used, such as {:?}", all.len(), built.len(), top.closure().len(), top.closure().first().map(|c| (&c.name, &c.folder)));
    // Each pair of a crate and one that it uses is a piece of work of its own, from the largest crate down, and what a crate needs first is made once.
    let mut pieces: Vec<(usize, Option<&Used>)> = vec![];
    for (i, of) in all.iter().enumerate() {
        pieces.extend(of.uses.iter().map(|each| (i, Some(each))));
        pieces.extend(of.uses.is_empty().then_some((i, None)));
    }
    let size = |of: &Crate| of.files.iter().map(|(_, text)| text.len()).sum::<usize>();
    pieces.sort_by_cached_key(|(i, _)| std::cmp::Reverse(size(&all[*i])));
    let ready: Vec<OnceLock<Option<Ready>>> = all.iter().map(|_| OnceLock::new()).collect();
    let (next, lines) = (AtomicUsize::new(0), Mutex::new(()));
    std::thread::scope(|scope| {
        for worker in 0..12 {
            let (next, lines, all, built, pieces, ready) = (&next, &lines, &all, &built, &pieces, &ready);
            scope.spawn(move || {
                let work = std::env::temp_dir().join(format!("leaves-{}-{worker}", std::process::id()));
                while let Some((i, used)) = pieces.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let of = &all[*i];
                    let Some((package, built)) = self::of(built, of) else { continue };
                    let say = |gone: &str, what: &str, why: String, cut: usize| {
                        let _one = lines.lock().unwrap();
                        println!("{}", serde_json::json!({"crate": of.name, "gone": gone, "is": what, "why": why, "left": 100 - cut}));
                    };
                    let prepared = ready[*i].get_or_init(|| {
                        let on: Vec<(String, Text)> = of
                            .files
                            .iter()
                            .map(|(n, t)| (n.clone(), rox::conditions::unwrapped(&rox::conditions::settled(t, &of.features, of.wrappers()), of.hands_on())))
                            .collect();
                        let plain = |files: &[(String, Text)]| files.iter().map(|(n, t)| (n.clone(), string(t))).collect::<Vec<_>>();
                        let whole = match resolved(package, built, &plain(&on), "", &work) {
                            Ok(whole) => whole,
                            Err(why) => {
                                say("", "not ours", why, 0);
                                return None;
                            }
                        };
                        let functions_of = on.iter().map(|(_, t)| functions(t)).collect();
                        Some((on, functions_of, whole))
                    });
                    let Some((on, functions_of, whole)) = prepared else { continue };
                    let others = |name: &str| rox::source::get(&of.uses, name).map(rox::check::sources).unwrap_or_default();
                    if let Some((name, gone)) = used {
                        let sources = rox::check::sources(gone);
                        let files: Vec<(&str, &[char])> = on.iter().map(|(n, t)| (n.as_str(), t.as_slice())).collect();
                        let missing = [(name.clone(), sources)];
                        let (mut refusals, mut more): (Vec<Spot>, BTreeSet<Spot>) = (vec![], BTreeSet::new());
                        // As with the prover, a place that is refused goes, or its body does, and the rest gets another try.
                        for round in 0..12 {
                            let found = match without_from(&files, &missing, &refusals, Lost::default(), &others) {
                                Ok(found) => found,
                                Err(stop) => {
                                    let text = on.iter().find(|(n, _)| *n == stop.file).map(|(_, t)| t.as_slice()).unwrap_or_default();
                                    let line = text[..stop.offset].iter().filter(|c| **c == '\n').count() + 1;
                                    let words: String = text[stop.offset..(stop.offset + 100).min(text.len())].iter().collect();
                                    say(name, "stop", format!("{} [{} line {line}] {words}", stop.why, stop.file), 0);
                                    break;
                                }
                            };
                            let asides: BTreeSet<&Spot> = found.asides.iter().chain(&more).collect();
                            let part = |file: &String| -> (BTreeSet<usize>, Vec<(usize, usize)>) {
                                let cuts = found.cuts.iter().filter(|(f, _)| f == file).flat_map(|(_, cuts)| cuts.iter().copied()).collect();
                                (asides.iter().filter(|(f, _)| f == file).map(|(_, at)| *at).collect(), cuts)
                            };
                            let made: Vec<(String, String)> = on
                                .iter()
                                .zip(functions_of)
                                .map(|((file, text), functions)| {
                                    let (asides, cuts) = part(file);
                                    (file.clone(), left(text, functions, &asides, &cuts))
                                })
                                .collect();
                            let count = |text: &str| text.chars().filter(|c| !c.is_whitespace()).count();
                            let size: usize = on.iter().map(|(_, t)| count(&string(t))).sum();
                            let share = 100 - (100 * made.iter().map(|(_, t)| count(t)).sum::<usize>() / size.max(1)).min(100);
                            let why = match resolved(package, built, &made, name, &work) {
                                Ok(left) => {
                                    let is_compared = !whole.is_empty() && !left.is_empty();
                                    let (other, renamed) = if is_compared { differing(whole, &left) } else { (vec![], 0) };
                                    let shown = other.iter().take(5).cloned().collect::<Vec<_>>().join("\n");
                                    say(
                                        name,
                                        if other.is_empty() { "ok" } else { "differs" },
                                        if is_compared {
                                            format!("{round} {} of {}, {renamed} by another path {shown}", other.len(), left.len())
                                        } else {
                                            format!("{round} not compared")
                                        },
                                        share,
                                    );
                                    break;
                                }
                                Err(why) => why,
                            };
                            let before = refusals.len() + more.len();
                            for (file, at) in spots(&why, on) {
                                let which = on.iter().position(|(n, _)| *n == file).unwrap_or_default();
                                match functions_of[which].iter().filter(|f| f.body < at && at < f.end).min_by_key(|f| f.end - f.body) {
                                    Some(within) => {
                                        more.insert((file, within.name_at));
                                    }
                                    None if !refusals.contains(&(file.clone(), at)) => refusals.push((file, at)),
                                    None => {}
                                }
                            }
                            if before == refusals.len() + more.len() || round == 11 {
                                say(
                                    name,
                                    if [BY_CONSTANT, LATE].contains(&why.as_str()) { "unclear" } else { "broken" },
                                    why.lines().take(3).collect::<Vec<_>>().join("\n"),
                                    share,
                                );
                                break;
                            }
                        }
                    }
                }
                let _ = std::fs::remove_dir_all(&work);
            });
        }
    });
}
