//! Prove crates with Rattle, and read what it prints.
//!
//! Rattle, its standard library and its logic come as one file that the `pack` tool makes. `grotto-prover`, which rat uses too, gets
//! that file and starts it in Docker, without a network. We ask for the same four steps as Rattle's own build rules, in bazel/proofs.bzl, for each crate and each
//! crate that it uses. A crate is proved when its theorem and the types of it are. Its folder is named after a hash
//! of all that goes into it, so a crate that is proved once is there for all that use it.

use crate::rules::{canonical, sha256};
use crate::{Unavailable, at};
use grotto_prover::{RECIPE, Setup, told};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

const LIMIT: u32 = 900; // seconds, once it is our turn, or as long as three steps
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
static MINUTES: AtomicU32 = AtomicU32::new(STEP / 60);

/// Let a step take this long. A crate with many impls can need an hour.
pub fn allow(minutes: u32) {
    MINUTES.store(minutes.max(1), Relaxed);
}

pub fn minutes() -> u32 {
    MINUTES.load(Relaxed)
}

/// Whether it is longer than usual.
pub fn is_patient() -> bool {
    minutes() > STEP / 60
}

/// How long all of one run may take, in seconds.
fn limit() -> u32 {
    LIMIT.max(3 * 60 * minutes())
}

/// What `ONE` says in the log of such a crate.
const LATE: &str = "rox: this step took too long";
const ONE: &str = r#"cd /rattle/work/$1 && touch . && [ ! -e proved ] || exit 0
for each in $(cat needs); do [ -e ../$each/proved ] || { echo "error: a crate that this one uses is not proved" > log; exit 0; }; done
find . -mindepth 1 -maxdepth 1 ! -name src ! -name proofs ! -name steps ! -name needs -exec rm -rf {} +
result=failed
[ -z "$END" ] || STEP='$((END - $(date +%s) + 1))' # all its steps end by then
sed "s| bazel-out/[^ ]*/rattle | timeout $STEP&|" steps > limited
sh -e limited > log 2>&1
case $? in 0) result=proved;; 124|143) echo "$LATE" >> log;; esac
# Another crate reads only these. The rest is several megabytes.
find . -mindepth 1 -maxdepth 1 ! -name src ! -name proofs ! -name steps ! -name needs ! -name log ! -name '*.rti' ! -name '*.rtc' ! -name '*.contracts' ! -name '*.contracts.*' -exec rm -rf {} +
rm -rf *.cache
touch $result
"#;

/// Prove the crates in $level, some at once. They share the processors, so one can be late only because of the others.
/// Then it gets a turn alone, if there is time. If one is late even so, the rest would be too: they are mostly copies of one crate.
const LEVEL: &str = r#"echo $level | xargs -n1 -P$jobs sh /rattle/one
for each in $level; do
  case "$quick" in *" $each "*) continue;; esac
  [ $jobs -gt 1 ] && grep -qx "$LATE" $each/log || continue
  [ $((end - $(date +%s))) -gt 60 ] || break
  END=$end sh /rattle/one $each
  ! grep -qx "$LATE" $each/log || break
done
"#;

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
    /// The seconds that one step of it may take, if that is less than usual, so that one that is late costs little.
    /// It is no part of the answer's name: what is proved in less time is proved.
    pub quick: u32,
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
    /// How long a step could take.
    #[serde(default)]
    pub minutes: u32,
}

impl Verdict {
    /// The same, saying so if it took too long.
    pub fn explained(self) -> Verdict {
        if self.late { Verdict { problems: vec![], failed: Some(late()), ..self } } else { self }
    }
}

/// Why there is no answer about a crate that took too long.
pub fn late() -> String {
    format!(
        "Rattle needs more than {} minutes for one step of it. Rox tries that again after a day, once its files change, or with a larger `--minutes`.",
        minutes()
    )
}

/// What the name of a copy has in it if nobody needs its answer yet. Rattle sees the name without that and what follows.
pub const GUESS: &str = "_guess";

pub type Crates = BTreeMap<String, Arc<Package>>;
pub type Verdicts = BTreeMap<String, Verdict>;
/// Something that proves several crates at once, each under a name.
pub type Build<'a> = dyn Fn(&Crates) -> Result<Verdicts, Unavailable> + Sync + 'a;

fn docker(words: &[&str], input: Option<&mut (dyn Read + Send)>) -> Result<Output, Unavailable> {
    grotto_prover::docker(words, input).map_err(unavailable)
}

fn unavailable(why: grotto_prover::Error) -> Unavailable {
    Unavailable(why.0)
}

/// All that it printed, with its errors last.
fn words(output: &Output) -> String {
    [&output.stdout, &output.stderr].map(|said| String::from_utf8_lossy(said).trim().to_string()).join("\n").trim().to_string()
}

/// Where Rox keeps what it can make again.
pub fn cache() -> PathBuf {
    let given = std::env::var_os("XDG_CACHE_HOME").filter(|v| !v.is_empty()).map(PathBuf::from);
    given.unwrap_or_else(|| std::env::home_dir().unwrap_or_default().join(".cache")).join("rox")
}

/// Where the prover's file may be. ROX_RATTLE can say.
fn prover_files() -> Result<Vec<PathBuf>, Unavailable> {
    if let Some(given) = std::env::var_os("ROX_RATTLE").filter(|v| !v.is_empty()).map(PathBuf::from) {
        return if given.exists() { Ok(vec![given]) } else { Err(Unavailable(format!("ROX_RATTLE is {}, and that isn't there.", given.display()))) };
    }
    let program = std::env::current_exe().ok().and_then(|p| p.canonicalize().ok()).unwrap_or_default();
    let near = program.ancestors().skip(1).take(4).flat_map(|folder| [folder.to_path_buf(), folder.join("_build")]);
    Ok(near.map(|folder| folder.join(told("file"))).collect())
}

fn up(fetch: &grotto_prover::Fetch) -> Result<(), Unavailable> {
    let site = std::env::var("ROX_SITE").ok().filter(|v| !v.is_empty());
    let setup = Setup { container: container(), options: vec![], files: prover_files()?, cache: cache(), site, fetch };
    setup.start(|| ()).map_err(unavailable)
}

/// Have the prover's container up. The first time, this takes a minute to unpack its file. It doesn't download that.
pub fn start() -> Result<(), Unavailable> {
    let is_here = || prover_files().is_ok_and(|all| all.iter().any(|p| p.exists())) || cache().join(told("file")).exists();
    let has_image = || docker(&["image", "inspect", &grotto_prover::image()], None).map(|done| done.status.success());
    let missing = || {
        format!(
            "Rox needs {}, which has Rattle in it. `rox setup` downloads it, 158 MB. Or put it in ~/.cache/rox, or set ROX_RATTLE to its path.",
            told("file")
        )
    };
    prover_files()?;
    if !is_here() && !has_image()? {
        docker(&["info"], None)
            .and_then(|done| if done.status.success() { Ok(()) } else { Err(Unavailable(format!("Docker isn't running. {}", words(&done)))) })?;
        return Err(Unavailable(missing()));
    }
    up(&|_, _| Err(missing()))
}

/// Download the prover's file, unless it is here, and have Docker ready to use it. ROX_SITE can name another place to get it from.
pub fn setup() -> Result<(), Unavailable> {
    up(&download)
}

/// Get one part of it. `curl` comes with macOS, Windows and most of Linux.
fn download(from: &str, to: &mut dyn Write) -> Result<(), String> {
    // In a file of its own, since `curl` starts again when it has to try again.
    let piece = cache().join(format!("{}.part", unique()));
    let done = Command::new("curl")
        .args(["--fail", "--location", "--silent", "--show-error", "--retry", "3", "--output"])
        .arg(&piece)
        .arg(from)
        .stdin(Stdio::null())
        .status();
    let copied = match done {
        Ok(status) if status.success() => {
            std::fs::File::open(&piece).and_then(|mut piece| std::io::copy(&mut piece, to)).map(|_| ()).map_err(|error| format!("{from}: {error}"))
        }
        Ok(_) => Err(format!("{from} can't be downloaded.")),
        Err(_) => Err("`rox setup` needs `curl`.".to_string()),
    };
    let _ = std::fs::remove_file(&piece);
    copied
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
            RECIPE["environment"].as_object().into_iter().flatten().map(|(k, v)| format!("{k}={}", quoted(v.as_str().unwrap_or_default()))).collect();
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
        let given: Vec<&str> = RECIPE["steps"][step].as_array().into_iter().flatten().filter_map(|w| w.as_str()).collect();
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
            return Err(Unavailable("The prover's recipe has a word that Rox doesn't know.".to_string()));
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

/// Those that get less time for a step, and no turn alone after one that was late, and how many seconds that is.
/// One that is only used was proved before, and is proved again only because the container no longer has it. So it gets all the time.
pub fn hurried(tops: &BTreeMap<String, Arc<Place>>) -> (Vec<&str>, u32) {
    let quick = || tops.values().filter(|p| p.package.quick > 0);
    (quick().map(|p| p.hash.as_str()).collect(), quick().map(|p| p.package.quick).min().unwrap_or(0))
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
    let (quick, shorter) = hurried(tops);
    let mut lines = format!(
        "mark={mark}\njobs={jobs}\nquick=' {} '\nLATE='{LATE}'\nend=$(($(date +%s) + {} - 30))\ncd /rattle/new/$mark && mkdir -p /rattle/work\n",
        quick.join(" "),
        limit()
    );
    lines += "for each in */; do [ -e /rattle/work/$each ] || mv $each /rattle/work/; done\ncp one /rattle/one\ncd /rattle/work\n";
    for depth in 0..=made.values().map(|p| p.depth).max().unwrap_or(0) {
        let level: Vec<&str> = made.values().filter(|p| p.depth == depth).map(|p| p.hash.as_str()).collect();
        lines += &format!("level='{}'\n{LEVEL}", level.join(" "));
    }
    for (name, Place { hash, .. }) in tops.iter().map(|(name, place)| (name, &**place)) {
        lines += &format!("echo; echo \"$mark {name} $([ -e {hash}/proved ] && echo proved || echo failed)\"; cat {hash}/log\n");
    }
    lines += &format!("echo; echo \"$mark\"; ls -1td */ | tail -n +{KEPT} | xargs rm -rf; rm -rf /rattle/new/$mark; ");
    lines += "find /rattle/new -mindepth 1 -maxdepth 1 -mmin +1440 -exec rm -rf {} +\n";
    add("run", &lines)?;
    let step = format!("STEP={}\ncase \" {} \" in *\" $1 \"*) STEP={shorter};; esac", 60 * minutes(), quick.join(" "));
    add("one", &format!("{step}\nLATE='{LATE}'\n{ONE}"))?;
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
    // A step that takes this long can also take most of the memory, so then there is only one at a time.
    let archive = packed(&made, &tops, &mark, if is_patient() { 1 } else { jobs()? })?;
    let limit = limit();
    let unpack = format!("mkdir -p /rattle/new/{mark} && tar -C /rattle/new/{mark} -xf -");
    let unpacked = docker(&["exec", "-i", &container(), "sh", "-c", &unpack], Some(&mut archive.as_slice()))?;
    if !unpacked.status.success() {
        return Err(Unavailable(words(&unpacked)));
    }
    let done = stoppable(&["flock", "/rattle/lock", "timeout", &limit.to_string(), "sh", &format!("/rattle/new/{mark}/run")])?;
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
        return Err(Unavailable(if late {
            format!("Rattle didn't finish in {limit} seconds.")
        } else {
            format!("The prover stopped.\n{}", end_of(&words(&done)))
        }));
    }
    let mut found = Verdicts::new();
    for (name, proved, said) in parts {
        let problems = if proved { vec![] } else { problems(&said, &tops[&name].hash) };
        let late = !proved && said.lines().any(|line| line == LATE);
        let failed = (!proved && problems.is_empty()).then(|| format!("Rattle failed without naming a place in the file.\n{}", end_of(&said)));
        let quick = tops[&name].package.quick;
        let minutes = if quick > 0 { minutes().min(quick / 60) } else { minutes() };
        found.insert(name, Verdict { proved, problems, failed, late, minutes }.explained());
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
    // Someone can kill this program so that it can't call `stop`. Its end of the input then closes, and `cat` is done.
    // `timeout` only ends the first of several processes. The others would go on and hold the lock, so then all of them go.
    let first = format!(
        "trap : TERM; echo $$ > {pid}; exec 3<&0; {{ cat <&3; rm -f {pid}; kill -TERM -$$; }} > /dev/null 2>&1 & \
         \"$@\" < /dev/null 3<&-; code=$?; kill $!; case $code in 124|143) kill -TERM -$$;; esac; exit $code"
    );
    running().push(pid.clone());
    let done = held(&[&["exec", "-i", &name, "sh", "-c", &first, "sh"], words].concat());
    running().retain(|p| *p != pid);
    docker(&["exec", &name, "rm", "-f", &pid], None)?;
    done
}

/// Run Docker with an input that says nothing, and that closes when Docker or this program ends.
fn held(words: &[&str]) -> Result<Output, Unavailable> {
    let stuck = |error: std::io::Error| Unavailable(format!("Docker doesn't answer: {error}"));
    let mut child = Command::new("docker").args(words).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(stuck)?;
    let _open = child.stdin.take(); // or waiting would close it
    child.wait_with_output().map_err(stuck)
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
