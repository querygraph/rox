//! What Blood proved about each function of a package, as `verdicts-1`.
//!
//! Box reads the functions from the source, and lists every one that has a body. Then it asks Blood, and gives each function
//! what Blood said about it. A function that Blood's prover says nothing about is listed too, without a verdict and with the
//! reason, so that a reader never has to work out what is missing.

use crate::Unavailable;
use crate::blood::{self, Blood, Def, LIMIT, Site};
use crate::package::{Package, is_test};
use crate::report::Clause;
use crate::source::{self, Declared};
use grotto_verdicts::{Asked, Function, Verdict, Verdicts, Why, approved};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// The name that Box's reports are under.
pub const TOOL: &str = "box";

/// The one thing that Blood's compiler is asked to prove of a function. It is about the checks that Blood lists and no others:
/// Blood's list leaves out a unary minus, for one, and the check of a `requires` at a call.
pub const ASKED: &str = "the checks that Blood lists in it can't fail";

/// The versions of Blood that this Box was tried with. Blood's answers change from one version to the next, and Box reads
/// none from a version that it wasn't tried with: it would have to guess at what changed.
pub const TRIED: [&str; 5] = ["0.0.24", "0.0.25", "0.0.26", "0.0.28", "0.0.29"];

/// The version in what `blood --version` says, as in `blood 0.0.24 (store vintage #e480e909)`.
pub fn version(line: &str) -> Option<&str> {
    line.strip_prefix("blood ")?.split_whitespace().next()
}

/// The cause of every function's `unknown` with a Blood of another version.
pub const UNTRIED: &str = "Blood is of a version that this Box wasn't tried with";

/// Why Box reads nothing from a Blood that says this of its version.
fn untried(line: &str) -> String {
    let says = if line.is_empty() { "says nothing".to_string() } else { format!("says `{}`", short(line)) };
    format!(
        "`blood --version` {says}, and this Box was tried with Blood {} and {}. Blood's answers change from one version to the next, so Box reads none from another.",
        TRIED[..TRIED.len() - 1].join(", "),
        TRIED[TRIED.len() - 1]
    )
}

/// Why Box reads nothing from the Blood that it found.
#[derive(Clone, Debug)]
pub struct Untried {
    /// For the `unknown` of every function.
    pub cause: &'static str,
    /// For a person.
    pub said: String,
    /// What `blood --version` said, if it said something.
    pub line: Option<String>,
}

/// What `blood --version` says, if that is a version that this Box was tried with.
pub fn tried(blood: &dyn Blood) -> Result<String, Untried> {
    let silent = |said: String| Untried { cause: "Blood gave no answer", said, line: None };
    let line = match blood.ask(&["--version"], LIMIT) {
        Ok(said) if said.status == 0 => blood::stripped(&said.out),
        Ok(said) => {
            let wrote = blood::start(if said.err.is_empty() { &said.out } else { &said.err });
            return Err(silent(format!("`blood --version` ended with status {} and wrote: {wrote}", said.status)));
        }
        Err(none) => return Err(silent(none.said(&["--version"]))),
    };
    if version(&line).is_some_and(|version| TRIED.contains(&version)) {
        return Ok(line);
    }
    Err(Untried { cause: UNTRIED, said: untried(&line), line: Some(line) })
}

/// How the reason for a check that Blood didn't prove ends, after it has named the check and its place.
pub const STAYS: &str = " The check stays in the program and stops it there if it fails.";

/// The cause of the `unknown` of a function in which Blood lists a check of a kind that this Box has no word for.
pub const STRANGE: &str = "a kind of check that this Box doesn't know";

/// What Blood proves and what it doesn't, for the functions whose listed checks are all proved or that have none.
const NO_MORE: &str = "Blood lists checks of arithmetic and of bounds, and proves nothing else about the function or about what it calls.";

/// A function with a body that Box found in a file of the package.
#[derive(Clone, Debug)]
pub struct Found {
    /// The file, from the package's folder, with `/`.
    pub file: String,
    /// The name in reports. In one file no two functions have the same: a second one of a name gets `#2` after it.
    pub name: String,
    pub declared: Declared,
    /// Its `requires` and `ensures`, each with its line.
    pub clauses: Vec<(Clause, u64)>,
    /// Its head without those, with one space between all words: `pub fn count(rows: u64, size: u64) -> u64`.
    pub head: String,
}

/// Use Blood tokens for reviews. Only the registry report follows its older, text-based reader.
fn contract(blank: &str, declared: &Declared) -> (String, Vec<(Clause, u64)>) {
    let (mut kept, mut from) = (String::new(), declared.bytes.0);
    let mut clauses = Vec::new();
    for rule in &declared.clauses {
        let (at, end) = (rule.keyword.start, rule.end);
        kept.push_str(&blank[from..at]);
        kept.push(' ');
        from = end;
        let condition = source::words(&blank[rule.keyword.end..end]);
        let said = format!("{} {condition}", &blank[rule.keyword.clone()]);
        clauses.push((Clause { said, at, end }, source::line_at(blank, at)));
    }
    kept.push_str(&blank[from..declared.head_end]);
    (source::words(&kept), clauses)
}

/// What a file declares, and what of that Box reports on.
struct Scanned {
    /// Every function at the top of a file, also one without a body, by file and name.
    top: BTreeMap<(String, String), usize>,
    found: Vec<Found>,
}

/// The name of each function of one file in a report, in the order given. No two are the same.
///
/// Blood names the functions at the top of a file, so those keep their names. The others have the names that a registry gives
/// them: if a type has the same method from two traits, each has its trait in the name, as in `shop.Row.Heavy.weight`, and a
/// method that is alone has none. So a name doesn't depend on the order in the file. What is still the same after that, which
/// no code that Blood takes should have, gets `#2` and so on.
pub fn names(declared: &[Declared]) -> Vec<String> {
    let short: Vec<String> = declared.iter().map(Declared::full).collect();
    let is_held = |i: usize| declared[i].inside.is_some();
    let is_alone = |i: usize| (0..declared.len()).filter(|&other| is_held(other) && short[other] == short[i]).count() == 1;
    let told: Vec<String> = (0..declared.len()).map(|i| if is_held(i) && !is_alone(i) { declared[i].with_trait() } else { short[i].clone() }).collect();
    // The functions at the top come first in the count, so that a number never goes to one of them before another kind.
    let mut order: Vec<usize> = (0..declared.len()).collect();
    order.sort_by_key(|&i| declared[i].inside.is_some());
    let mut named = told.clone();
    for (at, &i) in order.iter().enumerate() {
        let before = order[..at].iter().filter(|&&earlier| told[earlier] == told[i]).count();
        if before > 0 {
            named[i] = format!("{}#{}", told[i], before + 1);
        }
    }
    named
}

/// The functions with a body in the package's own files that are no tests: file by file, in the order of each file.
pub fn scan(package: &Package) -> Result<Vec<Found>, Unavailable> {
    Ok(scanned(package)?.found)
}

fn scanned(package: &Package) -> Result<Scanned, Unavailable> {
    let mut all = Scanned { top: BTreeMap::new(), found: vec![] };
    for file in package.own() {
        let text = package.text(file)?;
        let (blank, declared) = (source::blanked(&text), source::declared(&text));
        for each in declared.iter().filter(|each| each.inside.is_none()) {
            *all.top.entry((file.clone(), each.full())).or_default() += 1;
        }
        let with_body: Vec<Declared> = declared.into_iter().filter(|each| each.has_body).collect();
        for (each, name) in with_body.iter().zip(names(&with_body)) {
            let (head, clauses) = contract(&blank, each);
            all.found.push(Found { file: file.clone(), name, declared: each.clone(), clauses, head });
        }
    }
    Ok(all)
}

/// A kind of check in words, as "the check of ..". `None` for a kind that this Box doesn't know.
///
/// These are the kinds that Blood's prover lists: `prove_sites_for` in `compiler/drive/profile/types_prove.blood` of Blood.
fn operation(what: &str) -> Option<String> {
    let known = match what {
        "int_add" => "an addition",
        "int_sub" => "a subtraction",
        "int_mul" => "a multiplication",
        "int_div" => "a division",
        "int_rem" => "a remainder",
        "shl" | "shr" => "a shift",
        "Index" => "an index",
        "BufGet" => "a read at an index",
        "BufSet" => "a write at an index",
        "SliceSub" | "BufSlice" => "a slice",
        "StrSlice" => "a slice of a string",
        "StrByte" => "a byte of a string",
        "LoadLe" | "StoreLe" | "LaneGet" | "BufStrView" | "BufCopyBytes" | "BufGrowU8" | "BufPop" | "BufIntoStr" | "simd_load" | "simd_store" => {
            return Some(format!("the bounds of `{what}`"));
        }
        _ => return None,
    };
    Some(known.to_string())
}

/// `1 check` or `3 checks`.
fn checks(count: usize) -> String {
    if count == 1 { "1 check".to_string() } else { format!("{count} checks") }
}

impl Found {
    fn why(&self, cause: &str, message: &str, line: u64) -> Why {
        Why { cause: cause.to_string(), message: message.to_string(), file: self.file.clone(), line, waits_for: None }
    }

    /// Where Blood puts a check, in words, and the line to show it at: its own if it is in this function's file.
    fn at(&self, site: &Site, package: &Package) -> (String, u64) {
        let is_here = site.line > 0 && package.has(&site.file) == Some(&self.file);
        match (is_here, site.line > 0) {
            (true, _) => (format!("at line {}, column {}", site.line, site.col), site.line),
            (false, true) => (format!("at line {}, column {} of {}", site.line, site.col, site.file), self.declared.line),
            (false, false) => ("for which Blood gives no place".to_string(), self.declared.line),
        }
    }

    /// The reasons that a function's contract gives, whatever else is known: Blood's prover says nothing about an `ensures`.
    fn of_contract(&self) -> Vec<Why> {
        let said = |clause: &Clause| {
            format!("`{}`: Blood doesn't say whether it proved this. What it doesn't prove of a contract, it checks while the program runs.", clause.said)
        };
        let ensures = self.clauses.iter().filter(|(clause, _)| !clause.is_requires());
        ensures.map(|(clause, line)| self.why("an `ensures` that Blood's prover doesn't report on", &said(clause), *line)).collect()
    }

    /// What a person approves of a function: its head and each `requires` and `ensures`, ignoring comments and normalizing
    /// gaps between tokens. The digest is of those and of the function's name. A function without such a clause has nothing
    /// that Blood holds it to, and so nothing to approve.
    ///
    /// A type that the head names can have a condition of its own, as in `type Percent = u64 where self <= 100`. That
    /// condition is no part of this, so a change to it changes no digest.
    pub fn promise(&self) -> Option<Value> {
        if self.clauses.is_empty() {
            return None;
        }
        let rules: Vec<&str> = self.clauses.iter().map(|(clause, _)| clause.said.as_str()).collect();
        let mut reviewed = json!({"function": self.name, "signature": self.head, "rules": rules});
        // Earlier previews folded spaces inside strings. Even a one-space literal could match an old
        // approval of a two-space literal. Require one fresh review for contracts containing strings.
        if self.head.contains('"') || rules.iter().any(|rule| rule.contains('"')) {
            reviewed["literal_spaces"] = json!("preserved");
        }
        let digest = approved::digest(&reviewed);
        Some(json!({"digest": digest, "signature": self.head, "rules": rules}))
    }

    /// What its callers have to see to. Blood proves the function's checks with these taken for granted.
    fn given(&self) -> Vec<String> {
        self.clauses.iter().filter(|(clause, _)| clause.is_requires()).map(|(clause, _)| clause.said.clone()).collect()
    }

    /// `sentence` says the verdict to a person in one line. Where nothing is left to prove, it also says what becomes of a contract.
    fn judged(&self, verdict: Verdict, asked: Option<Verdict>, mut why: Vec<Why>, sentence: &str) -> Judged {
        why.extend(self.of_contract());
        let is_settled = verdict == Verdict::Partial && asked.is_none_or(|asked| asked == Verdict::Proved);
        let more = if is_settled && !self.clauses.is_empty() { ", and checks its contract while the program runs" } else { "" };
        let asked = asked.map(|verdict| Asked { text: ASKED.to_string(), verdict }).into_iter().collect();
        let function = Function { file: self.file.clone(), function: self.name.clone(), line: self.declared.line, verdict, given: self.given(), asked, why };
        Judged { function, sentence: format!("{sentence}{more}"), stops: vec![], checks: None, sites: None }
    }

    /// The verdict on a function that Blood's prover read, from the checks that it lists there.
    fn read(&self, def: &Def, package: &Package) -> Judged {
        let unproved: Vec<&Site> = def.sites.iter().filter(|site| !site.proved).collect();
        let proved = def.sites.len() - unproved.len();
        let strange: Vec<&Site> = def.sites.iter().filter(|site| operation(&site.what).is_none()).collect();
        if !strange.is_empty() {
            let said = |site: &&Site| {
                let (place, line) = self.at(site, package);
                let message =
                    format!("Blood lists a check of the kind `{}` {place}, and this Box doesn't know that kind. A newer Blood may have added it.", site.what);
                self.why(STRANGE, &message, line)
            };
            let sentence = "Blood lists a check of a kind that this Box doesn't know";
            return self.judged(Verdict::Unknown, Some(Verdict::Unknown), strange.iter().map(said).collect(), sentence);
        }
        if def.sites.is_empty() {
            let message = format!("Blood lists no check in this function, so it had nothing to prove here. {NO_MORE}");
            return self.judged(
                Verdict::Partial,
                None,
                vec![self.why("no check that Blood lists", &message, self.declared.line)],
                "Blood lists no check in it",
            );
        }
        if unproved.is_empty() {
            let message = format!(
                "Blood proved every check that it lists in this function, which is {}, so none of them can stop the program. {NO_MORE}",
                checks(proved)
            );
            let sentence = if proved == 1 { "Blood proved its 1 check in advance".to_string() } else { format!("Blood proved all {proved} checks in advance") };
            let why = vec![self.why("Blood proves only the checks that it lists", &message, self.declared.line)];
            return self.judged(Verdict::Partial, Some(Verdict::Proved), why, &sentence);
        }
        let said = |site: &&Site| {
            let (operation, (place, line)) = (operation(&site.what).unwrap_or_default(), self.at(site, package));
            let message = format!("Blood didn't prove that the check of {operation} {place} can't fail.{STAYS}");
            self.why(&format!("the check of {operation} stays in the program"), &message, line)
        };
        let (all, left) = (def.sites.len(), unproved.len());
        let (verdict, sentence) = match (proved, all) {
            (0, 1) => (Verdict::Open, "Blood didn't prove its 1 check, which can stop the program".to_string()),
            (0, _) => (Verdict::Open, format!("Blood proved none of its {all} checks, and each can stop the program")),
            _ => (Verdict::Partial, format!("Blood proved {proved} of {all} checks in advance, and {left} can stop the program")),
        };
        // The reasons begin with these checks, one for each.
        Judged { stops: (0..left).collect(), ..self.judged(verdict, Some(Verdict::Open), unproved.iter().map(said).collect(), &sentence) }
    }

    /// A function that Blood's prover says nothing about, with what is known of why.
    fn unread(&self) -> Judged {
        let (cause, message, sentence) = match &self.declared.inside {
            Some(holder) => {
                let article = if holder.kind == "impl" { "an" } else { "a" };
                (
                    format!("a function inside {article} `{}`, which Blood's prover doesn't list", holder.kind),
                    format!("Blood's prover lists no function inside `{}`, so it says nothing about the checks in this one.", holder.words()),
                    format!("Blood's prover reads no function inside {article} `{}`", holder.kind),
                )
            }
            None if self.declared.is_generic => (
                "a function with type parameters, which Blood's prover skips".to_string(),
                "Blood's prover skips a function with type parameters, so it says nothing about the checks in this one.".to_string(),
                "Blood's prover skips a function with type parameters".to_string(),
            ),
            None => (
                "a function that Blood's prover left out".to_string(),
                "Blood's prover left this function out and doesn't say why. Among those that it leaves out are functions that need a service which nothing provides."
                    .to_string(),
                "Blood's prover left it out".to_string(),
            ),
        };
        self.judged(Verdict::Unknown, Some(Verdict::Unknown), vec![self.why(&cause, &message, self.declared.line)], &sentence)
    }

    /// A function of a package about which Blood gave no answer at all. The cause is the sentence too.
    fn unanswered(&self, cause: &str, message: &str) -> Judged {
        self.judged(Verdict::Unknown, Some(Verdict::Unknown), vec![self.why(cause, message, self.declared.line)], cause)
    }
}

/// A function with its verdict, and the words that say it to a person in one line.
#[derive(Clone, Debug)]
pub struct Judged {
    pub checks: Option<Checks>,
    sites: Option<Vec<Site>>,
    pub function: Function,
    pub sentence: String,
    /// Which of the function's reasons, counted from 0, name a check that stays in the program and can stop it there.
    pub stops: Vec<usize>,
}

/// Static sites listed by the prover. An unread function has no count. A read function can have two zero counts.
#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct Checks {
    pub proved: usize,
    pub remaining: usize,
}

/// What Box says of a function beside its verdict.
#[derive(Clone, Debug)]
pub struct Beside {
    pub checks: Option<Checks>,
    /// None means that no list is available. Some(empty) is a real empty list.
    pub sites: Option<Vec<Site>>,
    pub needs: Vec<String>,
    /// The verdict in one line, for a person.
    pub sentence: String,
    /// Its contract, if it states one: `{"digest", "signature", "rules"}`.
    pub promise: Option<Value>,
    /// Which of its reasons, counted from 0, name a check that stays in the program and can stop it there.
    pub stops: Vec<usize>,
}

/// A report on a package, and how the check went.
#[derive(Clone, Debug)]
pub struct Outcome {
    pub verdicts: Verdicts,
    /// What else Box says of each function of `verdicts`, in their order.
    pub beside: Vec<Beside>,
    /// What `blood --version` said, if it said it.
    pub blood: Option<String>,
    /// What went wrong, if Blood refused the package or gave no answer. The report then lists every function without a verdict.
    pub said: Option<String>,
    /// 0 if every check that Blood lists is proved and Blood's prover read every function, 1 if not, and 2 if there is no answer.
    pub status: u8,
}

/// One line of at most 300 characters.
fn short(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() > 300 { line.chars().take(299).collect::<String>() + "…" } else { line }
}

/// What Blood says about the package, for each function that Box finds in it.
pub fn of(blood: &dyn Blood, package: &Package) -> Result<Outcome, Unavailable> {
    let scanned = scanned(package)?;
    let outcome = |judged: Vec<Judged>, line: Option<&str>, said: Option<String>, status: u8| -> Result<Outcome, Unavailable> {
        // Each function that Box found has one verdict, and they are in the same order.
        let (functions, beside) = judged
            .into_iter()
            .zip(&scanned.found)
            .map(|(each, found)| {
                let detail = Beside {
                    sentence: each.sentence,
                    promise: found.promise(),
                    stops: each.stops,
                    checks: each.checks,
                    sites: each.sites,
                    needs: found.declared.needs.clone(),
                };
                (each.function, detail)
            })
            .unzip();
        let made = Verdicts::new(TOOL, &package.unit(), functions).checked();
        let verdicts = made.map_err(|wrong| Unavailable(format!("Box made a report that no reader would take: {wrong}")))?;
        Ok(Outcome { verdicts, beside, blood: line.map(str::to_string), said, status })
    };
    let none = |cause: &str, said: String, status: u8, line: Option<&str>| {
        let message = format!("{}: {}", cause, short(&said));
        let judged = scanned.found.iter().map(|each| each.unanswered(cause, &message)).collect();
        outcome(judged, line, Some(format!("{cause}: {said}")), status)
    };
    let ask = |words: &[&str]| blood::answer(blood, words, LIMIT).map_err(|silent| silent.said(words));

    // Which Blood this is comes first, since Box reads the answers of no other version than those that it was tried with.
    let line = match tried(blood) {
        Ok(line) => line,
        Err(Untried { cause, said, line }) => return none(cause, said, 2, line.as_deref()),
    };
    let line = Some(line.as_str());

    let (check, status) = match ask(&["check"]) {
        Ok(answer) => answer,
        Err(said) => return none("Blood gave no answer", said, 2, line),
    };
    if !blood::is_ok(&check, status) {
        return none("Blood refuses the package", blood::why(&check), 1, line);
    }
    let sigs = match ask(&["map", ".", "--sig"]).and_then(|(map, status)| blood::signatures(&map, status)) {
        Ok(sigs) => sigs,
        Err(said) => return none("Blood gave no list of its functions", said, 2, line),
    };
    let proved = match ask(&["profile", "--prove", "."]).and_then(|(profile, status)| blood::proved(&profile, status)) {
        Ok(proved) => proved,
        Err(said) => return none("Blood's prover gave no result", said, 2, line),
    };

    // Blood's answers are about the package's own code: not its tests, and not the packages that it uses, which Blood unpacks under `.blood`.
    let own = |file: &str| !is_test(file) && !file.contains(".blood/");
    let lost = |what: &str, name: &str, file: &str| {
        Unavailable(format!(
            "{what} `{name}` in {file}, and Box doesn't find a function of that name at the top of that file. So Box can't say where it is, and reports nothing."
        ))
    };
    let mut defs = BTreeMap::<(String, String), &Def>::new();
    for def in proved.defs.iter().filter(|def| own(&def.file)) {
        let file = package.has(&def.file).ok_or_else(|| lost("Blood's prover names", &def.name, &def.file))?;
        let key = (file.clone(), def.name.clone());
        if scanned.top.get(&key) != Some(&1) || defs.insert(key, def).is_some() {
            return Err(lost("Blood's prover names", &def.name, &def.file));
        }
    }
    for sig in sigs.iter().filter(|sig| sig.kind == "fn" && own(&sig.file)) {
        // Blood lists its own library and the packages in use as well. What isn't in a file of this package is theirs.
        if let Some(file) = package.has(&sig.file)
            && !scanned.top.contains_key(&(file.clone(), sig.name.clone()))
        {
            return Err(lost("Blood lists", &sig.name, &sig.file));
        }
    }

    let key = |each: &Found| (each.file.clone(), each.name.clone());
    let judge = |each: &Found| match defs.get(&key(each)).filter(|_| each.declared.inside.is_none()) {
        Some(def) => {
            let mut judged = each.read(def, package);
            judged.sites = Some(def.sites.clone());
            if judged.function.verdict != Verdict::Unknown {
                let remaining = judged.stops.len();
                judged.checks = Some(Checks { proved: def.sites.len() - remaining, remaining });
            }
            judged
        }
        None => each.unread(),
    };
    let judged: Vec<Judged> = scanned.found.iter().map(judge).collect();
    // What the prover says about a function has to be in the report. It isn't if the function has no body here.
    let with_body: BTreeSet<(String, String)> = scanned.found.iter().filter(|each| each.declared.inside.is_none()).map(key).collect();
    if let Some((file, name)) = defs.keys().find(|key| !with_body.contains(*key)) {
        return Err(Unavailable(format!(
            "Blood's prover lists checks for `{name}` in {file}, and Box finds no body of that function there. So Box reports nothing."
        )));
    }
    let is_settled = |each: &Judged| each.function.verdict == Verdict::Partial && each.function.asked.iter().all(|asked| asked.verdict == Verdict::Proved);
    let status = u8::from(!judged.iter().all(is_settled));
    outcome(judged, line, None, status)
}
