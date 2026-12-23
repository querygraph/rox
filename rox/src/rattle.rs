//! Prove crates with Rattle, and read what it prints.
//!
//! Rattle, its standard library and its logic come as one file that the `pack` tool makes. Docker runs it, without
//! a network. We ask for the same four steps as Rattle's own build rules, in bazel/proofs.bzl, for each crate and each
//! crate that it uses. A crate is proved when its theorem and the types of it are. Its folder is named after a hash
//! of all that goes into it, so a crate that is proved once is there for all that use it.

use crate::rules::{canonical, sha256};
use crate::{Unavailable, at};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, LazyLock, Mutex};

pub static PROVER: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("../prover.json")).expect("prover.json is JSON"));
const LIMIT: u32 = 900; // seconds, once it is our turn
const KEPT: u32 = 100; // crates whose proofs stay in the container
pub const BY_HAND: &str = "a proof by hand";
const TACTIC: &str = "from RattleGenerated.Prelude use ThisTarget
mod proofs ⦃this_target : ThisTarget⦄ where

pub from Rattle.core.specs.Lemmas.Auto use auto as default_tactic
";

/// The same with what is known of lists by their elements. It is slower, and costs other code its proofs, so only a crate whose rules read elements gets it.
const BY_ELEMENT: &str = "from RattleGenerated.Prelude use ThisTarget
mod proofs ⦃this_target : ThisTarget⦄ where

from Rattle.core.specs.Lemmas.Auto use with_elements
from native.List use elements

pub ruleset default_tactic = (with_elements, elements)
";

/// One crate. It is proved only if each step says so and all that it uses is proved.
/// How long one step of a crate may take, in seconds. Some crates would take hours, and all the memory that there is.
const STEP: u32 = 300;
/// What `ONE` says in the log of such a crate.
const LATE: &str = "rox: this step took too long";
const ONE: &str = r#"cd /rattle/work/$1 && touch . && [ ! -e proved ] || exit 0
for each in $(cat needs); do [ -e ../$each/proved ] || { echo "error: a crate that this one uses is not proved" > log; exit 0; }; done
find . -mindepth 1 -maxdepth 1 ! -name src ! -name proofs ! -name steps ! -name needs -exec rm -rf {} +
result=failed
sed "s| bazel-out/[^ ]*/rattle | timeout $STEP&|" steps > limited
sh -e limited > log 2>&1
case $? in 0) result=proved;; 124|143) echo "$LATE" >> log;; esac
# Another crate reads only these. The rest is several megabytes.
find . -mindepth 1 -maxdepth 1 ! -name src ! -name proofs ! -name steps ! -name needs ! -name log ! -name '*.rti' ! -name '*.rtc' ! -name '*.contracts' ! -name '*.contracts.*' -exec rm -rf {} +
rm -rf *.cache
touch $result
"#;

fn told(key: &str) -> &'static str {
    PROVER[key].as_str().unwrap_or_default()
}

fn image() -> String {
    format!("rox-rattle:{}", told("id"))
}

pub fn container() -> String {
    format!("rox-rattle-{}", told("id"))
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Package {
    pub root: String,
    /// Each path below `src/`, and its text.
    pub files: BTreeMap<String, String>,
    pub edition: String,
    pub features: Vec<String>,
    /// With THIS_CRATE for its name.
    pub invariants: String,
    /// Whether its constants run another crate's functions.
    pub const_eval: bool,
    /// Whether its rules read elements.
    pub by_element: bool,
    /// Each crate that it uses, by name.
    pub uses: BTreeMap<String, Arc<Package>>,
    /// Its name, if that isn't the one that it is asked for by.
    pub called: String,
}

impl Package {
    /// A hash of all that is in it.
    pub fn digest(&self) -> String {
        let uses: BTreeMap<_, _> = self.uses.iter().map(|(name, each)| (name, each.digest())).collect();
        let mut all = vec![
            json!(self.root),
            json!(self.files),
            json!(self.edition),
            json!(self.features),
            json!(self.invariants),
            json!(self.const_eval),
            json!(uses),
            json!(self.called),
        ];
        all.extend(self.by_element.then_some(json!(BY_ELEMENT)));
        let all = json!(all);

        sha256(canonical(&all).as_bytes())
    }
}

impl Package {
    fn tactic(&self) -> String {
        if self.by_element { BY_ELEMENT } else { TACTIC }.to_string()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Goal {
    pub name: String,
    pub line: usize,
    pub text: String,
}

/// One error. Without goals, Rattle refused the code before it proved anything.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Problem {
    pub message: String,
    /// A path in the crate's folder.
    pub file: String,
    pub line: usize,
    pub column: usize,
    pub goals: Vec<Goal>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Verdict {
    pub proved: bool,
    pub problems: Vec<Problem>,
    /// Why there is no answer about this crate. Others in the same build can still have theirs.
    #[serde(skip)]
    pub failed: Option<String>,
    /// Whether that is because it took too long.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub late: bool,
}

impl Verdict {
    /// The same, saying so if it took too long.
    pub fn explained(self) -> Verdict {
        if self.late { Verdict { problems: vec![], failed: Some(late()), ..self } } else { self }
    }
}

/// Why there is no answer about a crate that took too long.
pub fn late() -> String {
    format!("Rattle needs more than {} minutes for one step of it. Rox tries that again after a day, or once its files change.", STEP / 60)
}

/// What the name of a copy has in it if nobody needs its answer yet. Rattle sees the name without that and what follows.
pub const GUESS: &str = "_guess";

pub type Crates = BTreeMap<String, Arc<Package>>;
pub type Verdicts = BTreeMap<String, Verdict>;
/// Something that proves several crates at once, each under a name.
pub type Build<'a> = dyn Fn(&Crates) -> Result<Verdicts, Unavailable> + Sync + 'a;

/// What Docker says to some words, with its errors in the same text, once it has read `input`.
fn docker<S: AsRef<std::ffi::OsStr>>(words: &[S], input: Option<&mut (dyn Read + Send)>) -> Result<Output, Unavailable> {
    let stuck = |error: std::io::Error| match error.kind() {
        std::io::ErrorKind::NotFound => Unavailable("Docker isn't installed.".to_string()),
        _ => Unavailable(format!("Docker doesn't answer: {error}")),
    };
    let (mut said, writer) = std::io::pipe().map_err(stuck)?;
    let mut command = Command::new("docker");
    command.args(words).stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() });
    command.stdout(writer.try_clone().map_err(stuck)?).stderr(writer);
    let mut child = command.spawn().map_err(stuck)?;
    drop(command); // it holds the writing end of the pipe
    let mut stdout = vec![];
    std::thread::scope(|scope| {
        if let (Some(mut to), Some(from)) = (child.stdin.take(), input) {
            // Docker may stop reading, and then its answer says why.
            scope.spawn(move || std::io::copy(from, &mut to).is_ok());
        }
        said.read_to_end(&mut stdout)
    })
    .map_err(stuck)?;
    Ok(Output { status: child.wait().map_err(stuck)?, stdout, stderr: vec![] })
}

fn words(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn ran(words_: &[&str], or: &str) -> Result<String, Unavailable> {
    let done = docker(words_, None)?;
    if done.status.success() { Ok(words(&done)) } else { Err(Unavailable(format!("{or} {}", words(&done)))) }
}

fn exists(kind: &str, name: &str) -> Result<bool, Unavailable> {
    Ok(docker(&[kind, "inspect", name], None)?.status.success())
}

/// Where Rox keeps what it can make again.
pub fn cache() -> PathBuf {
    let given = std::env::var_os("XDG_CACHE_HOME").filter(|v| !v.is_empty()).map(PathBuf::from);
    given.unwrap_or_else(|| std::env::home_dir().unwrap_or_default().join(".cache")).join("rox")
}

/// Where the prover's file is, or None. ROX_RATTLE can say.
fn prover_file() -> Option<PathBuf> {
    if let Some(given) = std::env::var_os("ROX_RATTLE").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(given)).filter(|p| p.exists());
    }
    let program = std::env::current_exe().ok().and_then(|p| p.canonicalize().ok()).unwrap_or_default();
    let near = program.ancestors().skip(1).take(4).flat_map(|folder| [folder.to_path_buf(), folder.join("_build")]);
    near.chain([cache()]).map(|folder| folder.join(told("file"))).find(|p| p.exists())
}

/// Have the prover's container up. The first time, this takes a minute to unpack its file.
pub fn start() -> Result<(), Unavailable> {
    const STUCK: &str = "Docker can't start the prover.";
    let name = container();
    let asked = docker(&["container", "inspect", "--format", "{{.State.Running}}", &name], None)?;
    if !asked.status.success() {
        if !exists("image", &image())? {
            import()?;
        }
        let made = ran(&["run", "-d", "--init", "--platform", "linux/amd64", "--network", "none", "--name", &name, &image(), "sleep", "2147483647"], STUCK);
        if made.is_err() && !exists("container", &name)? {
            return made.map(|_| ());
        }
    } else if words(&asked) != "true" {
        ran(&["start", &name], STUCK)?;
    }
    Ok(())
}

/// Whether a file is the one that this Rox was made with.
fn is_ours(place: &Path) -> Result<bool, Unavailable> {
    let mut digest = Sha256::new();
    std::io::copy(&mut std::fs::File::open(place).map_err(at(place))?, &mut digest).map_err(at(place))?;
    Ok(digest.finalize().iter().map(|b| format!("{b:02x}")).collect::<String>() == told("sha256"))
}

/// Download the prover's file, unless it is here, and have Docker ready to use it. ROX_SITE can name another place to get it from.
pub fn setup() -> Result<(), Unavailable> {
    if !exists("image", &image())? && prover_file().is_none() {
        let site = std::env::var("ROX_SITE").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| told("site").to_string());
        let folder = cache();
        std::fs::create_dir_all(&folder).map_err(at(&folder))?;
        let partial = folder.join(format!("{}.{}", told("file"), unique()));
        let done = download(&site, &partial).and_then(|()| match is_ours(&partial)? {
            true => std::fs::rename(&partial, folder.join(told("file"))).map_err(at(&partial)),
            false => Err(Unavailable(format!("What {site} gave isn't the file that this Rox was made with."))),
        });
        if done.is_err() {
            let _ = std::fs::remove_file(&partial);
        }
        done?;
    }
    start()
}

/// Put the parts one after the other into a file. `curl` comes with macOS, Windows and most of Linux.
fn download(site: &str, to: &Path) -> Result<(), Unavailable> {
    let mut whole = std::fs::File::create(to).map_err(at(to))?;
    for part in PROVER["parts"].as_array().into_iter().flatten().filter_map(|p| p.as_str()) {
        let from = format!("{}/{part}", site.trim_end_matches('/'));
        say(&format!("Downloading {from}"));
        let piece = to.with_extension("part");
        let done = Command::new("curl")
            .args(["--fail", "--location", "--silent", "--show-error", "--retry", "3", "--output"])
            .arg(&piece)
            .arg(&from)
            .stdin(Stdio::null())
            .status();
        match done {
            Ok(status) if status.success() => {
                let copied = std::fs::File::open(&piece).and_then(|mut piece| std::io::copy(&mut piece, &mut whole));
                let _ = std::fs::remove_file(&piece);
                copied.map_err(at(to))?;
            }
            Ok(_) => return Err(Unavailable(format!("{from} can't be downloaded."))),
            Err(_) => return Err(Unavailable("`rox setup` needs `curl`.".to_string())),
        }
    }
    whole.flush().map_err(at(to))
}

fn import() -> Result<(), Unavailable> {
    ran(&["info", "--format", "{{.ServerVersion}}"], "Docker isn't running.")?;
    let Some(place) = prover_file() else {
        return Err(Unavailable(format!(
            "Rox needs {}, which has Rattle in it. `rox setup` downloads it, 158 MB. Or put it in ~/.cache/rox, or set ROX_RATTLE to its path.",
            told("file")
        )));
    };
    let open = || std::fs::File::open(&place).map_err(at(&place));
    if !is_ours(&place)? {
        return Err(Unavailable(format!("{} isn't the file that this Rox was made with, or it is damaged.", place.display())));
    }
    let path = "ENV PATH=/usr/sbin:/usr/bin:/sbin:/bin";
    let done = docker(&["import", "--platform", "linux/amd64", "--change", path, "-", &image()], Some(&mut open()?))?;
    if done.status.success() { Ok(()) } else { Err(Unavailable(format!("Docker can't unpack the prover. {}", words(&done)))) }
}

/// How many crates to prove at once. Each can take 5 GB and two processors, and others may be at work here too.
fn jobs() -> Result<u64, Unavailable> {
    let asked = words(&docker(&["info", "--format", "{{.NCPU}} {{.MemTotal}}"], None)?);
    let numbers: Vec<u64> = asked.split_whitespace().filter_map(|n| n.parse().ok()).collect();
    Ok(if let [processors, memory] = numbers[..] { (processors / 2).min(memory / 5_000_000_000).clamp(1, 8) } else { 1 })
}

/// A crate, and where it is proved.
pub struct Place {
    pub name: String,
    package: Arc<Package>,
    uses: BTreeMap<String, Arc<Place>>,
    depth: usize,
    pub hash: String,
}

pub type Made = BTreeMap<String, Arc<Place>>;

/// One Place for each package, however many crates use it.
pub fn place(name: &str, package: &Arc<Package>, made: &mut Made) -> Result<Arc<Place>, Unavailable> {
    let mut uses = BTreeMap::new();
    for (name, used) in &package.uses {
        uses.insert(name.clone(), place(name, used, made)?);
    }
    let name = if package.called.is_empty() { name.split(GUESS).next().unwrap_or(name) } else { &package.called };
    // While its hash is being made, a fixed word stands for it.
    let mut one = Place {
        name: name.to_string(),
        package: package.clone(),
        depth: uses.values().map(|u| u.depth + 1).max().unwrap_or(0),
        uses,
        hash: "THIS".to_string(),
    };
    let about =
        json!([told("id"), package.tactic(), ONE, name, package.digest(), one.uses.iter().map(|(n, u)| [n, &u.hash]).collect::<Vec<_>>(), one.steps()?]);
    one.hash = sha256(canonical(&about).as_bytes())[..24].to_string();
    Ok(made.entry(one.hash.clone()).or_insert_with(|| Arc::new(one)).clone())
}

/// A word as the shell reads it.
fn quoted(word: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "_@%+=:,./-".contains(c);
    if !word.is_empty() && word.chars().all(plain) { word.to_string() } else { format!("'{}'", word.replace('\'', "'\"'\"'")) }
}

impl Place {
    /// The crates that this one uses, itself or through others, each after those that it uses.
    pub fn below(&self) -> Vec<Arc<Place>> {
        let mut found: Vec<Arc<Place>> = vec![];
        for each in self.uses.values() {
            for other in each.below().into_iter().chain([each.clone()]) {
                if !found.iter().any(|f| f.name == other.name) {
                    found.push(other);
                }
            }
        }
        found
    }

    /// The crates that its own code names, each once, though it can have two names for one.
    fn named(&self) -> Vec<&Arc<Place>> {
        let mut found: Vec<&Arc<Place>> = vec![];
        for each in self.uses.values() {
            if !found.iter().any(|f| f.hash == each.hash) {
                found.push(each);
            }
        }
        found
    }

    fn at(&self, inside: &str) -> String {
        format!("work/{}/{inside}", self.hash)
    }

    fn made(&self, ending: &str) -> String {
        self.at(&format!("{}.{ending}", self.name))
    }

    /// The commands that prove it.
    fn steps(&self) -> Result<String, Unavailable> {
        let set: Vec<String> =
            PROVER["environment"].as_object().into_iter().flatten().map(|(k, v)| format!("{k}={}", quoted(v.as_str().unwrap_or_default()))).collect();
        let mut lines = String::new();
        for step in ["interface", "contracts", "theorem", "typing"] {
            let words: Vec<String> = self.words(step)?.iter().map(|w| quoted(w)).collect();
            lines += &format!("{} {}\n", set.join(" "), words.join(" "));
        }
        Ok(lines)
    }

    /// The words that the `pack` tool saw for a sample crate that uses only `std`, with this crate in its place.
    pub fn words(&self, step: &str) -> Result<Vec<String>, Unavailable> {
        let (package, sample) = (&*self.package, told("sample"));
        let given: Vec<&str> = PROVER["steps"][step].as_array().into_iter().flatten().filter_map(|w| w.as_str()).collect();
        let (source, built) = (format!("gen/{sample}/src/lib.rs"), format!("bazel-out/k8-fastbuild/bin/gen/{sample}/{sample}."));
        let for_constants = step == "interface" || package.const_eval;
        let (mut words, mut i): (Vec<String>, usize) = (vec![], 0);
        let mut add = |new: &[&str]| words.extend(new.iter().map(|w| w.to_string()));
        while i < given.len() {
            let (option, value) = (given[i], given.get(i + 1).copied().unwrap_or_default());
            if option == "--untracked" || option == source || option.starts_with(&built) {
                break; // what the step is about, which comes last
            }
            if !option.starts_with("--") {
                add(&[option]);
                i += 1;
                continue;
            }
            if option == "--crate-name" {
                add(&[option, &self.name]);
            } else if option == "--output" || option == "--codegen-output" {
                add(&[option, &value.replace(&built, &self.made(""))]);
            } else if !value.starts_with(&built) && (option != "--codegen-interface" || for_constants) {
                add(&[option, value]);
            }
            i += 2;
        }
        for feature in &package.features {
            add(&["--feature", &format!("{}/{feature}", self.name)]);
        }
        add(&["--edition", &format!("{}/{}", self.name, package.edition)]);
        if step == "typing" {
            for each in self.below() {
                add(&["--contracts", &each.made("contracts")]);
            }
            add(&[&self.made("theorem")]);
        } else {
            for (option, ending, wanted) in
                [("--interface", "rti", true), ("--codegen-interface", "rtc", for_constants), ("--contracts", "contracts", step != "interface")]
            {
                for each in self.named().into_iter().filter(|_| wanted) {
                    add(&[option, &each.made(ending)]);
                }
            }
            if step == "theorem" {
                add(&["--contracts", &self.made("contracts")]);
                for name in [(!package.invariants.is_empty()).then_some("Invariants.antt"), Some("Lib.antt")].into_iter().flatten() {
                    add(&["--antt", &format!("{name}={}", self.at(&format!("proofs/{name}")))]);
                }
            }
            if given.contains(&"--untracked") {
                add(&["--untracked"]);
            }
            add(&[&self.at(&format!("src/{}", package.root))]);
        }
        if words.iter().any(|w| w.contains(sample) && !w.contains(&self.name)) {
            return Err(Unavailable("prover.json has a word that Rox doesn't know.".to_string()));
        }
        Ok(words)
    }

    fn files(&self) -> Result<Vec<(String, String)>, Unavailable> {
        let mut found: Vec<(String, String)> = self.package.files.iter().map(|(path, text)| (beside_src(path), text.clone())).collect();
        found.push(("proofs/Lib.antt".to_string(), self.package.tactic()));

        if !self.package.invariants.is_empty() {
            found.push(("proofs/Invariants.antt".to_string(), self.package.invariants.replace("THIS_CRATE", &self.name)));
        }
        found.push(("steps".to_string(), format!("cd /rattle\n{}", self.steps()?)));
        found.push(("needs".to_string(), self.named().iter().map(|u| u.hash.as_str()).collect::<Vec<_>>().join("\n")));
        Ok(found)
    }
}

/// A file of the crate goes below `src`, or beside it if `#[path]` leads out of there. `krate.rs` lets none go further.
fn beside_src(path: &str) -> String {
    path.strip_prefix("../").map_or_else(|| format!("src/{path}"), str::to_string)
}

/// A word that nothing else has.
pub fn unique() -> String {
    let mut bytes = [0; 16];
    let read = std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut bytes));
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    sha256(format!("{bytes:?}{read:?}{now}{}", std::process::id()).as_bytes())[..32].to_string()
}

/// What to unpack in the container for these crates: their files, and the script that proves them.
fn packed(made: &Made, tops: &BTreeMap<String, Arc<Place>>, mark: &str, jobs: u64) -> Result<Vec<u8>, Unavailable> {
    let mut archive = tar::Builder::new(vec![]);
    let mut add = |path: &str, content: &str| {
        let mut entry = tar::Header::new_gnu();
        entry.set_size(content.len() as u64);
        entry.set_mode(0o644);
        archive.append_data(&mut entry, path, content.as_bytes()).map_err(at(Path::new(path)))
    };
    for place in made.values() {
        for (path, content) in place.files()? {
            add(&format!("{}/{path}", place.hash), &content)?;
        }
    }
    let mut lines = format!("mark={mark}\ncd /rattle/new/$mark && mkdir -p /rattle/work\n");
    lines += "for each in */; do [ -e /rattle/work/$each ] || mv $each /rattle/work/; done\ncp one /rattle/one\ncd /rattle/work\n";
    for depth in 0..=made.values().map(|p| p.depth).max().unwrap_or(0) {
        let level: Vec<&str> = made.values().filter(|p| p.depth == depth).map(|p| p.hash.as_str()).collect();
        lines += &format!("echo {} | xargs -n1 -P{jobs} sh /rattle/one\n", level.join(" "));
    }
    for (name, Place { hash, .. }) in tops.iter().map(|(name, place)| (name, &**place)) {
        lines += &format!("echo; echo \"$mark {name} $([ -e {hash}/proved ] && echo proved || echo failed)\"; cat {hash}/log\n");
    }
    lines += &format!("echo; echo \"$mark\"; ls -1td */ | tail -n +{KEPT} | xargs rm -rf; rm -rf /rattle/new/$mark; ");
    lines += "find /rattle/new -mindepth 1 -maxdepth 1 -mmin +1440 -exec rm -rf {} +\n";
    add("run", &lines)?;
    add("one", &format!("STEP={STEP}\nLATE='{LATE}'\n{ONE}"))?;
    archive.into_inner().map_err(at(Path::new("run")))
}

fn end_of(text: &str) -> String {
    let from = text.char_indices().rev().nth(1499).map_or(0, |(i, _)| i);
    text[from..].to_string()
}

/// Prove several crates at once.
pub fn build(crates: &Crates) -> Result<Verdicts, Unavailable> {
    let (mut made, mut tops, mark) = (Made::new(), BTreeMap::new(), unique());
    for (name, package) in crates {
        tops.insert(name.clone(), place(name, package, &mut made)?);
    }
    let archive = packed(&made, &tops, &mark, jobs()?)?;
    let unpack = format!("mkdir -p /rattle/new/{mark} && tar -C /rattle/new/{mark} -xf -");
    let unpacked = docker(&["exec", "-i", &container(), "sh", "-c", &unpack], Some(&mut archive.as_slice()))?;
    if !unpacked.status.success() {
        return Err(Unavailable(words(&unpacked)));
    }
    let done = stoppable(&["flock", "/rattle/lock", "timeout", &LIMIT.to_string(), "sh", &format!("/rattle/new/{mark}/run")])?;
    let log = String::from_utf8_lossy(&done.stdout);
    // What it said about each crate comes after a line with the mark, and one more mark ends it.
    let (mut parts, mut ended): (Vec<(String, bool, String)>, bool) = (vec![], false);
    for line in log.lines() {
        match line.strip_prefix(&mark).map(|rest| rest.split_whitespace().collect::<Vec<_>>()).as_deref() {
            Some([name, verdict]) => parts.push((name.to_string(), *verdict == "proved", String::new())),
            Some(_) => ended = true,
            None if !ended => parts.iter_mut().rev().take(1).for_each(|(_, _, said)| *said += &format!("{line}\n")),
            None => {}
        }
    }
    if !done.status.success() || !ended || !parts.iter().map(|(name, ..)| name).eq(tops.keys()) {
        let late = matches!(done.status.code(), Some(124 | 143));
        return Err(Unavailable(if late { format!("Rattle didn't finish in {LIMIT} seconds.") } else { format!("The prover stopped.\n{}", end_of(&log)) }));
    }
    let mut found = Verdicts::new();
    for (name, proved, said) in parts {
        let problems = if proved { vec![] } else { problems(&said, &tops[&name].hash) };
        let late = !proved && said.lines().any(|line| line == LATE);
        let failed = (!proved && problems.is_empty()).then(|| format!("Rattle failed without naming a place in the file.\n{}", end_of(&said)));
        found.insert(name, Verdict { proved, problems, failed, late }.explained());
    }
    Ok(found)
}

/// Where the container keeps the process of what runs there now, so that `stop` can end it. Otherwise it would hold the lock.
static RUNNING: Mutex<Vec<String>> = Mutex::new(vec![]);

fn running() -> std::sync::MutexGuard<'static, Vec<String>> {
    RUNNING.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn stoppable(words: &[&str]) -> Result<Output, Unavailable> {
    let (pid, name) = (format!("/tmp/rox-{}", unique()), container());
    // `timeout` only ends the first of several processes. The others would go on and hold the lock, so then all of them go.
    let first = format!("trap : TERM; echo $$ > {pid}; \"$@\"; code=$?; case $code in 124|143) kill -TERM -$$;; esac; exit $code");
    running().push(pid.clone());
    let done = docker(&[&["exec", &name, "sh", "-c", &first, "sh"], words].concat(), None);
    running().retain(|p| *p != pid);
    docker(&["exec", &name, "rm", "-f", &pid], None)?;
    done
}

/// Stop all that this process runs in the container.
pub fn stop() {
    for pid in running().iter() {
        let _ = docker(&["exec", &container(), "sh", "-c", &format!("kill -TERM -$(cat {pid}); rm -f {pid}")], None);
    }
}

/// The errors in a build's log that point into the folder `hash` of the prover's work.
pub fn problems(log: &str, hash: &str) -> Vec<Problem> {
    let (mut found, mut current, mut mine): (Vec<Problem>, Option<Problem>, bool) = (vec![], None, false);
    for line in log.lines() {
        if let Some(error) = re!(r"^error(?:\[\w+\])?: (.*)").captures(line) {
            (current, mine) = (Some(Problem { message: error[1].to_string(), ..Problem::default() }), false);
        } else if let (Some(place), true) = (re!(r"^ *--> work/(\w+)/(\S+?):(\d+):(\d+)").captures(line), current.is_some() || mine) {
            if &place[1] == hash && !mine {
                let number = |i: usize| place[i].parse().unwrap_or(0);
                found.extend(current.take().map(|p| Problem { file: place[2].to_string(), line: number(3), column: number(4), ..p }));
                mine = true;
            }
        } else if let Some(problem) = found.last_mut().filter(|_| mine) {
            if let Some(goal) = re!(r"^ +goal (\S+?)(?:, line (\d+))? : (.*)").captures(line) {
                let at = goal.get(2).and_then(|n| n.as_str().parse().ok()).unwrap_or(problem.line);
                problem.goals.push(Goal { name: goal[1].to_string(), line: at, text: goal[3].to_string() });
            } else if let Some(goal) = re!(r"^ +by hand (\S+) : ").captures(line) {
                problem.goals.push(Goal { name: goal[1].to_string(), line: problem.line, text: BY_HAND.to_string() });
            }
        }
    }
    // A step can say the same thing twice.
    let mut once: Vec<Problem> = vec![];
    for problem in found {
        if !once.contains(&problem) {
            once.push(problem);
        }
    }
    once
}

/// Write a line for a person or another tool, who may have stopped listening.
pub fn say(line: &str) {
    let _ = writeln!(std::io::stderr(), "{line}");
}
