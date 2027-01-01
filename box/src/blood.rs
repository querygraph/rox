//! Asks Blood, and reads what it answers.
//!
//! Box knows these answers from Blood 0.0.24, 0.0.25, 0.0.26, 0.0.28 and 0.0.29. Where an answer has another shape than Box knows, Box says so and
//! draws nothing from it.

use serde::Deserialize;
use serde_json::Value;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};

/// How long Blood may take for an answer, in seconds, unless a caller says otherwise.
pub const LIMIT: u64 = 300;

/// What Blood wrote, and the status that it ended with.
#[derive(Clone, Debug, Default)]
pub struct Said {
    pub status: i32,
    pub out: String,
    pub err: String,
}

/// Why there is nothing that Blood said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Silent {
    /// It hadn't ended after this many seconds, and Box stopped it.
    Late(u64),
    /// It couldn't be run.
    Missing(String),
}

impl Silent {
    /// This in words, for the command `blood WORDS`.
    pub fn said(&self, words: &[&str]) -> String {
        match self {
            Silent::Late(seconds) => format!("`blood {}` hadn't ended after {seconds} seconds, so Box stopped it.", words.join(" ")),
            Silent::Missing(why) => why.clone(),
        }
    }
}

/// Whatever answers as `blood` does in a package's folder: the program, or what it once answered, kept for a test.
pub trait Blood {
    /// What `blood` says to these words, if it ends within `limit` seconds.
    fn ask(&self, words: &[&str], limit: u64) -> Result<Said, Silent>;
}

/// The program `blood`, run in one folder.
pub struct Program {
    pub executable: PathBuf,
    pub folder: PathBuf,
}

/// The process that is running for us now, or 0. It leads a group of its own, so that what it started can be stopped with it.
static RUNNING: AtomicU32 = AtomicU32::new(0);

/// Stops every process of a group that we started.
fn stop_group(leader: u32) {
    if cfg!(unix) && leader != 0 {
        let _ = Command::new("kill").args(["-KILL", &format!("-{leader}")]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    }
}

/// Stops a process that we started, and what it started.
fn stop(child: &mut Child) {
    stop_group(child.id());
    let _ = child.kill();
    let _ = child.wait();
}

/// When we are asked to stop, stop Blood too. An editor stops a check that nobody waits for any more.
#[cfg(unix)]
pub fn stop_with_us() {
    use signal_hook::consts::{SIGINT, SIGTERM};
    let Ok(mut signals) = signal_hook::iterator::Signals::new([SIGINT, SIGTERM]) else { return };
    std::thread::spawn(move || {
        if let Some(signal) = signals.forever().next() {
            stop_group(RUNNING.load(Relaxed));
            std::process::exit(128 + signal);
        }
    });
}

#[cfg(not(unix))]
pub fn stop_with_us() {}

/// Reads all that a process writes, beside whatever else happens, so that it never waits for a reader.
fn reader<R: Read + Send + 'static>(from: Option<R>) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut all = vec![];
        if let Some(mut from) = from {
            let _ = from.read_to_end(&mut all);
        }
        all
    })
}

impl Program {
    /// Use the same compiler as `box antt`, including the editor override.
    pub fn at(folder: &Path) -> Program {
        let executable = box_antt::blood_program();
        Program { executable, folder: folder.to_path_buf() }
    }
}

impl Blood for Program {
    fn ask(&self, words: &[&str], limit: u64) -> Result<Said, Silent> {
        let missing = |error: std::io::Error| {
            Silent::Missing(format!("Box can't run `{}`: {error}. Blood has to be installed, or `BOX_BLOOD` has to name it.", self.executable.display()))
        };
        // An answer that Blood remembers could be one from before the files changed, so it is to work each one out here.
        let mut blood = Command::new(&self.executable);
        blood.args(words).current_dir(&self.folder).env("BLOOD_NO_VERDICT_CACHE", "1").env("BLOOD_CALLS", "off");
        blood.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut blood, 0);
        let mut child = blood.spawn().map_err(missing)?;
        RUNNING.store(child.id(), Relaxed);
        let (out, err) = (reader(child.stdout.take()), reader(child.stderr.take()));
        let start = Instant::now();
        // An answer is there when the program has ended and all that it wrote is read. Something that it started and left behind
        // can keep its output open, so the limit is on both.
        let mut ended = None;
        let late = loop {
            if ended.is_none() {
                match child.try_wait() {
                    Ok(Some(status)) => {
                        // From here on its number can belong to another program, so nothing is stopped by that number any more.
                        RUNNING.store(0, Relaxed);
                        ended = Some(status);
                    }
                    Ok(None) => {}
                    Err(error) => {
                        stop(&mut child);
                        RUNNING.store(0, Relaxed);
                        return Err(missing(error));
                    }
                }
            }
            if ended.is_some() && out.is_finished() && err.is_finished() {
                break false;
            }
            if start.elapsed() >= Duration::from_secs(limit) {
                break true;
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        let Some(status) = ended.filter(|_| !late) else {
            if ended.is_none() {
                stop(&mut child);
                RUNNING.store(0, Relaxed);
            }
            // The readers are left to themselves: one may wait for ever for something that still holds the output.
            return Err(Silent::Late(limit));
        };
        let text = |from: std::thread::JoinHandle<Vec<u8>>| String::from_utf8_lossy(&from.join().unwrap_or_default()).into_owned();
        let (out, err) = (text(out), text(err));
        Ok(Said { status: status.code().unwrap_or(-1), out, err })
    }
}

/// What Blood once answered about a package, read from files: `check.json`, `map.json`, `profile.json`, `test-native.json`
/// and `test-vm.json`, with `exit.txt` for the status of each. Box's tests ask this.
pub struct Kept {
    /// The folder with those files.
    pub answers: PathBuf,
    /// The file with what `blood --version` said.
    pub version: PathBuf,
}

impl Blood for Kept {
    fn ask(&self, words: &[&str], _limit: u64) -> Result<Said, Silent> {
        let name = match words {
            ["--version"] => {
                let said = std::fs::read_to_string(&self.version).map_err(|error| Silent::Missing(format!("{}: {error}.", self.version.display())))?;
                return Ok(Said { out: said, ..Said::default() });
            }
            ["check", "--json"] => "check",
            ["map", ".", "--sig", "--json"] => "map",
            ["profile", "--prove", ".", "--json"] => "profile",
            ["test", "--engine", "native", "--json"] => "test-native",
            ["test", "--engine", "vm", "--json"] => "test-vm",
            _ => return Err(Silent::Missing(format!("Nothing is kept for `blood {}`.", words.join(" ")))),
        };
        let statuses = self.read("exit.txt")?;
        let status = statuses.lines().filter_map(|line| line.split_once(' ')).find(|(of, _)| *of == name).and_then(|(_, status)| status.trim().parse().ok());
        let status = status.ok_or_else(|| Silent::Missing(format!("exit.txt has no status for {name}.")))?;
        Ok(Said { status, out: self.read(&format!("{name}.json"))?, err: String::new() })
    }
}

impl Kept {
    fn read(&self, name: &str) -> Result<String, Silent> {
        std::fs::read_to_string(self.answers.join(name)).map_err(|error| Silent::Missing(format!("{name}: {error}.")))
    }
}

/// Whether Python counts a character as white space. The registry's checker is in Python, which does so for four that Rust doesn't.
pub fn is_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// What Blood wrote, as that checker has it: each line end is one `\n`, and there is no white space around the text.
pub fn stripped(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n").trim_matches(is_space).to_string()
}

/// The first 900 characters of that, which is as much of a message of Blood's as a report keeps.
pub fn start(text: &str) -> String {
    stripped(text).chars().take(900).collect()
}

/// A complete JSON answer and the status of the process that wrote it. A stopped compiler can leave a whole document
/// on stdout. Treat that as no observation, even when it looks like a passing test or a refusal of the package.
pub fn told(blood: &dyn Blood, words: &[&str], limit: u64) -> Result<(Value, Said), Silent> {
    let said = blood.ask(&[words, &["--json"]].concat(), limit)?;
    let command = words.first().copied().unwrap_or_default();
    let failed = |why: &str| Silent::Missing(format!("`blood {}` ended with status {}. {why}", words.join(" "), said.status));
    // A test that Blood refused can have status 2. An ordinary failed test or check has status 1.
    if !(matches!(said.status, 0 | 1) || command == "test" && said.status == 2) {
        return Err(failed("No result was recorded."));
    }
    let Some(answer) = serde_json::from_str::<Value>(&said.out).ok().filter(Value::is_object) else {
        let reason = start(if said.err.is_empty() { &said.out } else { &said.err });
        return Err(failed(&format!("Expected a JSON object. {reason}")));
    };
    // `map` omits the flag. `profile` has its own refusal and no-check forms.
    if matches!(command, "test" | "check") && answer["ok"] != (said.status == 0) || said.status != 0 && answer["ok"] == true {
        return Err(failed("Its answer disagrees with that status."));
    }
    Ok((answer, said))
}

/// An answer as JSON, with the status.
pub fn answer(blood: &dyn Blood, words: &[&str], limit: u64) -> Result<(Value, i32), Silent> {
    told(blood, words, limit).map(|(answer, said)| (answer, said.status))
}

/// Why an answer isn't ok, in Blood's words: its message, or else its diagnostics.
pub fn why(answer: &Value) -> String {
    for key in ["message", "error"] {
        if let Some(text) = answer[key].as_str() {
            return text.chars().take(900).collect();
        }
    }
    let one = |each: &Value| each.as_str().or_else(|| each["message"].as_str()).map_or_else(|| each.to_string(), str::to_string);
    let all: Vec<String> = answer["diagnostics"].as_array().map(|all| all.iter().map(one).collect()).unwrap_or_default();
    all.join("; ").chars().take(900).collect()
}

/// Whether `why` gives the very text that the registry's checker gives for this answer. It does unless Blood gives a reason
/// that is no text, which the checker would write out in Python's way.
pub fn why_is_plain(answer: &Value) -> bool {
    let is_said = ["message", "error"].iter().any(|key| answer[*key].is_string());
    let is_text = |each: &Value| each.is_string() || each["message"].is_string();
    match answer.get("diagnostics") {
        _ if is_said => true,
        None => true,
        Some(Value::Array(all)) => all.iter().all(is_text),
        Some(_) => false,
    }
}

/// Whether a value counts as true where an answer is read as the registry's checker reads it, which is as Python does.
pub fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(yes) => *yes,
        Value::Number(number) => number.as_f64() != Some(0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(all) => !all.is_empty(),
        Value::Object(all) => !all.is_empty(),
    }
}

/// Whether Blood's prover found nothing to prove in a package, which it reports as a failure though its answer is whole: it
/// proved and checked nothing and skipped nothing, and the package has something that the prover doesn't read, such as a test.
/// (`compiler/drive/profile/query_prove.blood` in Blood has the rule.)
pub fn had_nothing_to_prove(profile: &Value) -> bool {
    let any = |key: &str| truthy(&profile[key]);
    profile["defs"].is_array() && any("cold") && !(any("proved") || any("checked") || any("skipped_fns"))
}

/// Whether an answer says that all went well. One that doesn't say counts as well, as long as Blood ended with status 0.
pub fn is_ok(answer: &Value, status: i32) -> bool {
    status == 0 && answer.get("ok").is_none_or(|ok| ok == true)
}

/// A check that Blood's compiler looked at: one place where the program stops if something is out of range.
#[derive(Clone, Debug, Deserialize, serde::Serialize)]
pub struct Site {
    pub file: String,
    #[serde(default)]
    pub line: u64,
    #[serde(default)]
    pub col: u64,
    /// The kind of check, in Blood's word, such as `int_add` or `Index`.
    pub what: String,
    /// Keep what the compiler actually reports. An omitted flag says nothing.
    pub located: Option<bool>,
    pub looped: Option<bool>,
    pub fn_name: Option<String>,
    /// Whether Blood proved that it can't fail, and so took it out.
    pub proved: bool,
}

/// A function that Blood's prover read, with its checks. One without a check is listed too.
#[derive(Clone, Debug, Deserialize)]
pub struct Def {
    pub name: String,
    pub file: String,
    /// How many of its checks Blood counts as proved, and how many as staying in the program.
    #[serde(default)]
    proved: Option<u64>,
    #[serde(default)]
    checked: Option<u64>,
    #[serde(default)]
    pub sites: Vec<Site>,
}

/// How many of these checks are proved, or how many are not.
fn count<'a>(sites: impl IntoIterator<Item = &'a Site>, proved: bool) -> u64 {
    sites.into_iter().filter(|site| site.proved == proved).count() as u64
}

/// What `blood profile --prove . --json` answers, if the prover ran.
#[derive(Clone, Debug)]
pub struct Proved {
    pub defs: Vec<Def>,
    /// How many functions the prover skipped. It names none of them.
    pub skipped: u64,
}

/// The answer of Blood's prover, or why there is none that Box can read. An answer that says it failed because there was
/// nothing to prove is read: it lists each function that the prover read, with no check.
pub fn proved(answer: &Value, status: i32) -> Result<Proved, String> {
    let nothing_to_prove = status == 1 && answer["ok"] == false && had_nothing_to_prove(answer);
    if !(nothing_to_prove || status == 0 && answer["ok"] == true) {
        let said = why(answer);
        return Err(if said.is_empty() { "Blood's prover ended without a result".to_string() } else { said });
    }
    if answer["schema_version"] != 1 {
        return Err(format!("Blood's prover answers in a form that this Box doesn't know (schema_version {})", answer["schema_version"]));
    }
    let defs = Vec::<Def>::deserialize(&answer["defs"]).map_err(|error| format!("Blood's prover answers in a form that this Box doesn't know ({error})"))?;
    if nothing_to_prove && defs.iter().any(|def| !def.sites.is_empty()) {
        return Err("Blood's prover says that it failed and that it found no check, and yet it lists one".to_string());
    }
    // Blood counts its checks as well as listing them. If the two differ, then the list isn't all of them, and what Box
    // would say about a function could leave a check out.
    for (counted, is_proved, kind) in [("proved", true, "proved"), ("checked", false, "left in the program")] {
        for def in &defs {
            let listed = count(&def.sites, is_proved);
            if let Some(said) = if is_proved { def.proved } else { def.checked }
                && said != listed
            {
                return Err(format!("Blood's prover gives {said} as the number of checks that it {kind} in {}, and lists {listed}", def.name));
            }
        }
        let listed = count(defs.iter().flat_map(|def| &def.sites), is_proved);
        match answer[counted].as_u64() {
            Some(said) if said == listed => {}
            Some(said) => return Err(format!("Blood's prover gives {said} as the number of checks that it {kind}, and lists {listed}")),
            None => return Err(format!("Blood's prover answers in a form that this Box doesn't know (no count of the checks that it {kind})")),
        }
    }
    Ok(Proved { defs, skipped: answer["skipped_fns"].as_u64().unwrap_or(0) })
}

/// A signature that `blood map . --sig --json` lists. It lists Blood's own library too.
#[derive(Clone, Debug, Deserialize)]
pub struct Sig {
    pub name: String,
    pub file: String,
    pub kind: String,
    pub visibility: String,
    pub sig: String,
}

/// The signatures that Blood lists.
pub fn signatures(answer: &Value, status: i32) -> Result<Vec<Sig>, String> {
    if !is_ok(answer, status) {
        return Err(format!("`blood map` gave no list of signatures: {}", why(answer)));
    }
    Vec::<Sig>::deserialize(&answer["sigs"]).map_err(|error| format!("`blood map` answers in a form that this Box doesn't know ({error})"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn what_blood_wrote_is_read_as_the_checker_reads_it() {
        assert_eq!(stripped("\u{1c} blood 0.0.24 (store vintage #e480e909)\r\n"), "blood 0.0.24 (store vintage #e480e909)");
        assert_eq!(start("\ta\r\nb\rc\n\n"), "a\nb\nc");
        assert_eq!(start(&"é".repeat(1000)).chars().count(), 900);
    }

    #[test]
    fn the_reason_is_in_blood_s_words() {
        assert_eq!(why(&json!({"ok": false, "message": "no"})), "no");
        assert_eq!(why(&json!({"ok": false, "error": "bad"})), "bad");
        assert_eq!(why(&json!({"diagnostics": ["one", {"message": "two"}, {"code": 3}]})), "one; two; {\"code\":3}");
        assert_eq!(why(&json!({"ok": false})), "");
        assert_eq!(why(&json!({"message": "é".repeat(1000)})).chars().count(), 900);
    }

    #[test]
    fn an_answer_in_another_form_is_not_read() {
        let site = json!({"file": "a.blood", "line": 3, "col": 5, "what": "int_add", "proved": false});
        let good = json!({"schema_version": 1, "ok": true, "proved": 0, "checked": 1, "skipped_fns": 2, "defs": [{"name": "a.f", "file": "a.blood", "sites": [site]}]});
        let read = proved(&good, 0).unwrap();
        assert_eq!((read.skipped, read.defs[0].sites[0].what.as_str()), (2, "int_add"));
        assert!(proved(&good, 1).is_err());
        // Nothing in the package has a check: Blood counts that as a failure, and its list is whole.
        let none = json!({"schema_version": 1, "ok": false, "proved": 0, "checked": 0, "cold": 1, "skipped_fns": 0, "defs": [{"name": "a.f", "file": "a.blood", "sites": []}]});
        assert_eq!(proved(&none, 1).unwrap().defs.len(), 1);
        // A stopped process can leave a complete-looking document. Only Blood's documented refusal is special.
        for status in [0, 2, 101, 137] {
            assert!(proved(&none, status).is_err());
        }
        // Any other failure is one.
        let mut failed = good.clone();
        failed["ok"] = json!(false);
        assert_eq!(proved(&failed, 1).unwrap_err(), "Blood's prover ended without a result");
        let mut odd = none.clone();
        odd["defs"][0]["sites"] = json!([site]);
        assert!(proved(&odd, 1).unwrap_err().contains("yet it lists one"));
        // What Blood answers for a package that it refuses has a number where the list is.
        assert_eq!(proved(&json!({"ok": false, "diagnostics": ["[check] rejected"], "defs": 0}), 1).unwrap_err(), "[check] rejected");
        assert!(proved(&json!({"schema_version": 2, "ok": true, "proved": 0, "checked": 0, "defs": []}), 0).unwrap_err().contains("schema_version 2"));
        assert!(proved(&json!({"schema_version": 1, "ok": true, "proved": 0, "checked": 0, "defs": 0}), 0).is_err());
        assert!(proved(&json!({"schema_version": 1, "ok": true, "proved": 0, "checked": 0, "defs": [{"name": "a.f"}]}), 0).is_err());
    }

    #[test]
    fn a_list_that_is_not_all_the_checks_is_not_read() {
        let site = |proved: bool| json!({"file": "a.blood", "line": 3, "col": 5, "what": "int_add", "proved": proved});
        let whole = json!({"schema_version": 1, "ok": true, "proved": 1, "checked": 1, "defs": [
            {"name": "a.f", "file": "a.blood", "proved": 1, "checked": 0, "sites": [site(true)]},
            {"name": "a.g", "file": "a.blood", "proved": 0, "checked": 1, "sites": [site(false)]}]});
        assert_eq!(proved(&whole, 0).unwrap().defs.len(), 2);
        // Blood counts a check that stays, and the list has none: with it, `a.f` would look done.
        let mut cut = whole.clone();
        cut["defs"][1]["sites"] = json!([]);
        assert_eq!(proved(&cut, 0).unwrap_err(), "Blood's prover gives 1 as the number of checks that it left in the program in a.g, and lists 0");
        cut["defs"][1]["checked"] = json!(0);
        assert_eq!(proved(&cut, 0).unwrap_err(), "Blood's prover gives 1 as the number of checks that it left in the program, and lists 0");
        let mut more = whole.clone();
        more["proved"] = json!(2);
        assert_eq!(proved(&more, 0).unwrap_err(), "Blood's prover gives 2 as the number of checks that it proved, and lists 1");
        let mut none = whole.clone();
        none.as_object_mut().unwrap().remove("checked");
        assert!(proved(&none, 0).unwrap_err().contains("no count of the checks that it left in the program"));
    }
}
