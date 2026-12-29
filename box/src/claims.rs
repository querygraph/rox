//! `box claims REQUEST.json --out DIR`: answer the claims of one request, each under its own name.
//!
//! Rat runs this. It takes the snapshot, supplies what other engines made, and works out the identity of every input. Box says
//! what each claim states, what it assumes and what came out. Blood's own checks, safety, the postcondition and an equality are
//! four claims with four answers, and none stands in for another. Box calls no other engine here.
//!
//! No path in an answer is absolute, and nothing in it has a time, so that two runs over the same files give the same answer.

use crate::blood::Program;
use crate::check;
use crate::package::Package;
use grotto_verdicts::{Function, Verdict, Why};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

/// The forms of the request, of `result.json`, and of the line on the standard output. All engines use them.
pub const REQUEST: &str = "engine-request-1";
pub const RESULT: &str = "engine-claims-1";
pub const RUN: &str = "engine-run-1";
const ENGINE: &str = "box";

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Operation {
    Check,
    Replay,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
enum Kind {
    Checks,
    Safety,
    Postcondition,
    /// The postcondition for the calls that return. It says nothing about traps or an end, and never stands in for the other.
    PostconditionIfReturns,
    Equality,
}

impl Kind {
    fn word(self) -> &'static str {
        match self {
            Kind::Checks => "checks",
            Kind::Safety => "safety",
            Kind::Postcondition => "postcondition",
            Kind::PostconditionIfReturns => "postcondition-if-returns",
            Kind::Equality => "equality",
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Unit {
    name: String,
    source: String,
    symbol: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Claim {
    name: String,
    kind: Kind,
    units: Vec<String>,
    spec: Option<String>,
    proof: Option<String>,
}

/// What another engine made of one of its units: its report, as that engine wrote it, and the files that the report names.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Supplied {
    unit: String,
    engine: String,
    report: PathBuf,
    files: Vec<PathBuf>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    format: String,
    engine: String,
    operation: Operation,
    /// The folder of the snapshot. Every path of a unit or a claim is relative to it.
    root: PathBuf,
    target: String,
    units: Vec<Unit>,
    claims: Vec<Claim>,
    supplied: Vec<Supplied>,
    /// For a replay, the folder that an earlier check wrote.
    saved: Option<PathBuf>,
}

/// How long one run of a tool may take, in seconds.
const LIMIT: u64 = 120;

fn plain(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

impl Request {
    fn read(text: &str) -> Result<Request, String> {
        let request: Request = serde_json::from_str(text).map_err(|error| format!("Box can't read the request: {error}."))?;
        if request.format != REQUEST || request.engine != ENGINE {
            return Err(format!("Box expects a request of the form {REQUEST} for the engine {ENGINE}."));
        }
        if request.claims.is_empty() || (request.operation == Operation::Replay) != request.saved.is_some() {
            return Err("A request needs a claim, and exactly a replay names what was saved.".into());
        }
        let mut units = BTreeSet::new();
        if !request.units.iter().all(|unit| plain(&unit.name) && units.insert(&unit.name)) {
            return Err("Each unit needs its own plain name.".into());
        }
        let mut supplied = BTreeSet::new();
        if !request.supplied.iter().all(|each| each.engine == "lox" && units.contains(&each.unit) && supplied.insert(&each.unit)) {
            return Err("Box takes at most one model for each unit, and only from Lox.".into());
        }
        let mut claims = BTreeSet::new();
        for claim in &request.claims {
            if !plain(&claim.name) || !claims.insert(&claim.name) {
                return Err(format!("The claim `{}` needs its own plain name.", claim.name));
            }
            let equality = claim.kind == Kind::Equality;
            let known = claim.units.iter().all(|name| units.contains(name));
            let sizes = if equality { 1..=2 } else { 1..=1 };
            if !known || !sizes.contains(&claim.units.len()) || equality != claim.spec.is_some() || (!equality && claim.proof.is_some()) {
                return Err(format!("The claim `{}` doesn't fit its kind, {}.", claim.name, claim.kind.word()));
            }
            // Box reads its own unit itself. The other one comes as a model.
            if supplied.contains(&claim.units[0]) || claim.units.get(1).is_some_and(|other| !supplied.contains(other)) {
                return Err(format!("The claim `{}` needs a unit of Box first, and a supplied model for any other.", claim.name));
            }
        }
        Ok(request)
    }

    fn unit(&self, name: &str) -> &Unit {
        self.units.iter().find(|unit| unit.name == name).expect("units were checked when the request was read")
    }
}

/// The manifests that Box looks for and doesn't find, between a source and the folder of its package. One that appears there
/// later takes the source out of the package.
fn missing_manifests(folder: &str, file: &str) -> Vec<String> {
    let mut found = vec![];
    let mut inner = Path::new(file).parent();
    while let Some(each) = inner.filter(|each| !each.as_os_str().is_empty()) {
        found.push(Path::new(folder).join(each).join("package.blood").to_string_lossy().into_owned());
        inner = each.parent();
    }
    found
}

/// A file of the snapshot. It has to be there, and no `..` or link may lead out.
fn inside(root: &Path, relative: &str) -> Result<PathBuf, String> {
    let path = Path::new(relative);
    let straight = !relative.is_empty() && !relative.contains('\\') && path.components().all(|part| matches!(part, Component::Normal(_)));
    let real = straight.then(|| root.join(path).canonicalize().ok()).flatten();
    real.filter(|real| real.starts_with(root) && real.is_file()).ok_or_else(|| format!("Box finds no file {relative} inside the project."))
}

/// How the project names a path inside it.
fn named(root: &Path, path: &Path) -> Result<String, String> {
    let inner = path.strip_prefix(root).map_err(|_| "A package lies outside the project.".to_string())?;
    let parts: Option<Vec<&str>> = inner.components().map(|part| part.as_os_str().to_str()).collect();
    Ok(parts.ok_or("A path isn't UTF-8.")?.join("/"))
}

fn overall(verdicts: &[Verdict]) -> u8 {
    if verdicts.is_empty() || verdicts.contains(&Verdict::Unknown) { 2 } else { u8::from(!verdicts.iter().all(|verdict| *verdict == Verdict::Proved)) }
}

/// Blood's own answer about the checks that it lists. A function with none has no answer, and never a proof.
fn sites(checks: Option<(usize, usize)>) -> Verdict {
    match checks {
        None | Some((0, 0)) => Verdict::Unknown,
        Some((_, 0)) => Verdict::Proved,
        Some(_) => Verdict::Open,
    }
}

fn reasons<'a>(root: &Path, all: impl IntoIterator<Item = &'a Why>) -> Vec<Value> {
    // A tool may name a file by where the snapshot lies, which differs from one run to the next.
    let place = root.to_string_lossy();
    all.into_iter().map(|why| json!({"cause": why.cause, "message": why.message.replace(place.as_ref(), "."), "line": why.line})).collect()
}

/// The reasons that belong to one question. A counterexample to another question of the same function is about that one.
fn about<'a>(row: &'a Function, text: &str) -> Vec<&'a Why> {
    let other = |why: &Why| {
        let breaks = |text: &str| why.message.contains(&format!(" breaks {text} in the Blood model"));
        let differs = text.starts_with(AGREES);
        why.cause == "counterexample" && !breaks(text) && (!differs || row.asked.iter().any(|asked| breaks(&asked.text)))
    };
    row.why.iter().filter(|why| !other(why)).collect()
}

const AGREES: &str = "result agrees with Spec.";

/// The form of the question about a function with a loop or one that calls itself.
fn looped(text: &str) -> bool {
    text.starts_with("satisfies ensures ") && text.ends_with(" whenever it returns")
}

/// The condition in the words of the claim, from any of the forms.
fn if_returned(text: &str) -> String {
    let clause = text.trim_start_matches(box_antt::RETURNING).trim_start_matches("returns and satisfies ").trim_start_matches("satisfies ");
    format!("{}{}", box_antt::RETURNING, clause.trim_end_matches(" whenever it returns"))
}

/// What an AnTT run says about one kind of claim. `row` and `records` come from the same report.
fn modelled(kind: Kind, row: &Function, records: &Value) -> Option<(Verdict, String, Value)> {
    let index = match kind {
        Kind::Checks => return None,
        Kind::Safety => 0,
        Kind::Postcondition => row.asked.iter().position(|asked| asked.text.starts_with("returns and satisfies ensures "))?,
        Kind::PostconditionIfReturns => {
            let find = |form: fn(&str) -> bool| row.asked.iter().position(|asked| form(&asked.text));
            let own = find(|text| text.starts_with(box_antt::RETURNING));
            // A loop has only this form. Elsewhere a proof of the stronger claim will do if the own one is too large.
            let stronger = find(|text| looped(text) || text.starts_with("returns and satisfies ensures "));
            match (own, stronger) {
                (Some(own), Some(other)) if row.asked[own].verdict == Verdict::Open && row.asked[other].verdict == Verdict::Proved => other,
                (Some(own), _) => own,
                (None, other) => other.filter(|at| looped(&row.asked[*at].text))?,
            }
        }
        Kind::Equality => row.asked.iter().position(|asked| asked.text.starts_with(AGREES))?,
    };
    let asked = row.asked.get(index)?;
    let list = if records["path"] == "embedded" { &records["embedded"] } else { records };
    Some((asked.verdict, asked.text.clone(), list[index].clone()))
}

/// How a claim depends on a path of the project.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Input {
    /// A file, or the model that another engine supplied.
    Read,
    /// A file that Box looks for and doesn't find.
    Absent,
    /// A folder whose Blood files are all read, so that a new one matters too.
    Listing,
}

impl Input {
    /// `digest` is of the file, or of the listing.
    fn record(self, path: &str, digest: &str) -> Value {
        match self {
            Input::Read => json!({"path": path, "sha256": digest}),
            Input::Absent => json!({"path": path, "absent": true}),
            Input::Listing => json!({"path": path, "listing": ".blood", "sha256": digest}),
        }
    }
}

/// What a claim depends on, by its path from the project.
type Inputs = BTreeMap<String, (Input, String)>;

/// The digest of a listing: each path from the folder, in the order of their bytes, with a line feed after it.
fn listed(files: &[String]) -> String {
    let mut names: Vec<&String> = files.iter().collect();
    names.sort();
    check::sha256(names.iter().map(|name| format!("{name}\n")).collect::<String>().as_bytes())
}

/// Whether Box lists every Blood file under a folder. It passes over hidden names and links, so a hidden Blood file or any link
/// means that something could count without being named.
fn all_listed(folder: &Path) -> Result<(), String> {
    for entry in std::fs::read_dir(folder).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let kind = entry.file_type().map_err(|error| error.to_string())?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if kind.is_symlink() || (name.starts_with('.') && name.ends_with(".blood")) {
            return Err(format!("Box can't identify what {name} brings into the package, since it is a link or hidden."));
        }
        if kind.is_dir() {
            all_listed(&entry.path())?;
        }
    }
    Ok(())
}

/// What came out for one claim, with what this claim alone read, used and wrote. Rat keeps or repeats each claim by itself.
struct Answer {
    verdict: Verdict,
    statement: String,
    given: Vec<String>,
    source: Value,
    more: Vec<(&'static str, Value)>,
    why: Vec<Value>,
    inputs: Inputs,
    artifacts: BTreeSet<String>,
}

/// The answer about code that Blood refuses, that Box has no model of, or that says nothing of this kind.
fn unanswered(unit: &Unit, claim: &Claim, line: Option<u64>, message: &str, inputs: Inputs) -> Answer {
    Answer {
        verdict: Verdict::Unknown,
        statement: format!("{}: {}", unit.symbol, claim.kind.word()),
        given: vec![],
        source: json!({"file": unit.source, "line": line}),
        more: vec![("checkers", json!([]))],
        why: vec![json!({"cause": "no answer", "message": message, "line": line})],
        inputs,
        artifacts: BTreeSet::new(),
    }
}

/// The digest of a file that was found already.
fn digest(path: &Path) -> Result<String, String> {
    std::fs::read(path).map(|bytes| check::sha256(&bytes)).map_err(|error| format!("Box can't read {}: {error}.", path.display()))
}

const KERNELS: [&str; 2] = ["antt-new", "antt-proved"];

struct Work<'a> {
    request: &'a Request,
    root: PathBuf,
    out: &'a Path,
}

impl Work<'_> {
    /// The package of a unit, the unit's file in it, and what Box reads or looks for there, as the project names it.
    fn package(&self, unit: &Unit) -> Result<(Package, String, Inputs), String> {
        let source = inside(&self.root, &unit.source)?;
        let (mut package, file) = Package::of(&source).map_err(|why| why.0)?;
        package.folder = package.folder.canonicalize().map_err(|error| error.to_string())?;
        let folder = named(&self.root, &package.folder)?;
        let mut inputs = Inputs::new();
        for name in &package.files {
            let path = if folder.is_empty() { name.clone() } else { format!("{folder}/{name}") };
            let digest = digest(&inside(&self.root, &path)?)?;
            inputs.insert(path, (Input::Read, digest));
        }
        inputs.insert(if folder.is_empty() { ".".into() } else { folder.clone() }, (Input::Listing, listed(&package.files)));
        inputs.extend(missing_manifests(&folder, &file).into_iter().map(|path| (path, (Input::Absent, String::new()))));
        Ok((package, file, inputs))
    }

    /// Blood keeps unpacked packages under `.blood`, and Box lists none of their files. So a package that comes with them gets
    /// no answer. This looks before Blood runs, since Blood may make the folder itself.
    fn identified(&self) -> Result<(), String> {
        for claim in &self.request.claims {
            let unit = self.request.unit(&claim.units[0]);
            let (package, _, _) = self.package(unit)?;
            all_listed(&package.folder)?;
        }
        Ok(())
    }

    fn keep(&self, name: &str, value: &Value) -> Result<(), String> {
        let path = self.out.join(name);
        let made = path.parent().map_or(Ok(()), std::fs::create_dir_all);
        made.and_then(|()| std::fs::write(&path, format!("{value:#}\n"))).map_err(|error| format!("Box can't write {name}: {error}."))
    }

    /// The files under one folder of the output, by their paths from the output.
    fn written(&self, folder: &str) -> Result<BTreeSet<String>, String> {
        Ok(box_antt::inventory(&self.out.join(folder))?.into_keys().map(|name| format!("{folder}/{name}")).collect())
    }

    /// What Blood says about the package of a unit. A package that it refuses is an answer, and a Blood that fails is none.
    fn checked(&self, unit: &Unit) -> Result<check::Checked, String> {
        let (package, _, _) = self.package(unit)?;
        let checked = check::check(&Program::at(&package.folder), &package.folder, None).map_err(|why| why.0)?;
        if checked.outcome.status == 2 {
            return Err(checked.outcome.said.unwrap_or_else(|| "Blood gave no answer.".into()));
        }
        Ok(checked)
    }

    fn checks(&self, unit: &Unit, claim: &Claim, checked: &check::Checked) -> Result<Answer, String> {
        let (_, file, inputs) = self.package(unit)?;
        let outcome = &checked.outcome;
        let mut found = outcome.verdicts.functions.iter().zip(&outcome.beside).filter(|(each, _)| each.function == unit.symbol && each.file == file);
        let (Some((row, beside)), None) = (found.next(), found.next()) else {
            return Ok(unanswered(unit, claim, None, "Box finds no single function of this name in the file.", inputs));
        };
        let report = format!("{}/report.json", claim.name);
        self.keep(&report, &checked.report())?;
        let counts = beside.checks.map(|checks| (checks.proved, checks.remaining));
        let verdict = sites(counts);
        let mut more = vec![("checkers", if verdict == Verdict::Unknown { json!([]) } else { json!(["blood"]) })];
        more.extend(counts.map(|(proved, remaining)| ("counts", json!({"proved": proved, "remaining": remaining}))));
        Ok(Answer {
            verdict,
            statement: format!("{}: {}", unit.symbol, crate::verdicts::ASKED),
            given: row.given.clone(),
            source: json!({"file": unit.source, "line": row.line}),
            more,
            why: if verdict == Verdict::Proved { vec![] } else { reasons(&self.root, &row.why) },
            inputs,
            artifacts: BTreeSet::from([report]),
        })
    }

    /// One run of AnTT, for the claims about a unit alone or for one equality. An equality gets its own run, so that an edit
    /// to the other side leaves the evidence about this side as it is.
    fn models(&self, unit: &Unit, claims: &[&Claim], checked: &check::Checked) -> Result<Vec<(String, Answer)>, String> {
        let (package, file, mut inputs) = self.package(unit)?;
        let all = |message: &str, inputs: &Inputs| -> Vec<(String, Answer)> {
            claims.iter().map(|claim| (claim.name.clone(), unanswered(unit, claim, None, message, inputs.clone()))).collect()
        };
        let equality = claims.iter().find(|claim| claim.kind == Kind::Equality);
        let mut promise = String::new();
        let mut companion = None;
        let mut other = None;
        if let Some(claim) = equality {
            let mut text = |name: &str| -> Result<PathBuf, String> {
                let path = inside(&self.root, name)?;
                inputs.insert(named(&self.root, &path)?, (Input::Read, digest(&path)?));
                Ok(path)
            };
            let spec = text(claim.spec.as_deref().ok_or("An equality needs a specification.")?)?;
            promise = digest(&spec)?;
            let proof = claim.proof.as_deref().map(&mut text).transpose()?;
            other = claim.units.get(1).map(|name| self.request.unit(name));
            let model = match other {
                Some(other) => {
                    let given = self.request.supplied.iter().find(|each| each.unit == other.name).ok_or("The request lacks a model.")?;
                    for path in std::iter::once(&given.report).chain(&given.files) {
                        let name = path.file_name().and_then(|name| name.to_str()).ok_or("A supplied file has no name.")?;
                        if inputs.insert(format!("supplied:{}/{name}", other.name), (Input::Read, digest(path)?)).is_some() {
                            return Err(format!("Two supplied files have the name {name}."));
                        }
                    }
                    Some(box_antt::Supplied {
                        report: given.report.clone(),
                        files: given.files.clone(),
                        symbol: other.symbol.clone(),
                        source: other.source.clone(),
                    })
                }
                None => None,
            };
            companion = Some(box_antt::Beside { spec, proof, model });
        }
        // Only what Blood takes has a model.
        if let Some(said) = &checked.outcome.said {
            return Ok(all(&said.replace(self.root.to_string_lossy().as_ref(), "."), &inputs));
        }
        if !checked.outcome.verdicts.functions.iter().any(|each| each.function == unit.symbol && each.file == file) {
            return Ok(all("Box finds no function of this name in the file.", &inputs));
        }
        let folder = claims[0].name.clone();
        let native = self.out.join(&folder);
        let returning = claims.iter().any(|claim| claim.kind == Kind::PostconditionIfReturns);
        let job = box_antt::Job { package: &package.folder, name: &unit.symbol, beside: companion, returning, out: &native, timeout: LIMIT };
        let report = box_antt::prove(job)?;
        let rows: Vec<Function> = serde_json::from_value(report["verdicts"]["functions"].clone()).map_err(|error| error.to_string())?;
        let ([row], records) = (rows.as_slice(), &report["definitions"][&unit.symbol]["claims"]) else {
            return Err("Box got no single answer about the function.".into());
        };
        if row.file != file || row.function != unit.symbol {
            return Err(format!("Blood finds {} in another file than {}.", unit.symbol, unit.source));
        }
        let artifacts = self.written(&folder)?;
        let mut answers = vec![];
        for claim in claims {
            let found = modelled(claim.kind, row, records);
            // A function outside the model has no questions at all, and one without `ensures` lacks the postcondition.
            let missing = found.is_none() && !row.asked.is_empty();
            let (mut verdict, mut text, mut record) = found.unwrap_or((Verdict::Unknown, claim.kind.word().into(), Value::Null));
            // The kernels compare values of the model, which has one even where Blood traps. A result also has to be returned.
            let mut returns = None;
            if claim.kind == Kind::Equality && verdict == Verdict::Proved {
                let (safe, question, proof) = modelled(Kind::Safety, row, records).ok_or("The function has no answer about its safety.")?;
                if safe == Verdict::Proved {
                    returns = Some(proof["theorem"].clone());
                } else {
                    (verdict, text, record) = (if safe == Verdict::Refuted { safe } else { Verdict::Open }, question, proof);
                }
            }
            let settled = verdict == Verdict::Proved || verdict == Verdict::Refuted;
            let mut more = vec![("checkers", if settled { json!(KERNELS) } else { json!([]) })];
            if settled {
                more.push(("theorem", record["theorem"].clone()));
            }
            more.extend(returns.map(|theorem| ("returns", theorem)));
            let mut why = if verdict == Verdict::Proved { vec![] } else { reasons(&self.root, about(row, &text)) };
            if missing {
                let message = if claim.kind == Kind::Postcondition && row.asked.iter().any(|asked| looped(&asked.text)) {
                    // The weaker claim has to be asked for by its name.
                    "Box can't show that a function with a loop or a recursion returns. Ask for postcondition-if-returns to have its clause checked for the calls that do."
                } else {
                    "The function states no postcondition."
                };
                why.push(json!({"cause": "no answer", "message": message, "line": row.line}));
            }
            if verdict == Verdict::Refuted {
                let mut witness = json!({"inputs": record["counterexample"], "checked_by": KERNELS});
                // The second value is what the specification gives. It can pass the inputs to the other side in another order.
                if !record["results"].is_null() {
                    witness["results"] = json!({unit.name.as_str(): record["results"]["blood"], "specification": record["results"]["specification"]});
                } else if claim.kind == Kind::Equality {
                    // Blood stops at this input, so there is no result to compare.
                    witness["traps"] = json!(true);
                }
                if claim.kind == Kind::PostconditionIfReturns {
                    witness["returned"] = record["returned"].clone();
                }
                more.push(("witness", witness));
            }
            answers.push((
                claim.name.clone(),
                Answer {
                    verdict,
                    statement: if claim.kind == Kind::Equality {
                        agreement(unit, other, claim.spec.as_deref().unwrap_or_default(), &promise)
                    } else {
                        let text = if claim.kind == Kind::PostconditionIfReturns { if_returned(&text) } else { text };
                        format!("{}: {text}", unit.symbol)
                    },
                    given: row.given.clone(),
                    source: json!({"file": unit.source, "line": row.line}),
                    more,
                    why,
                    inputs: inputs.clone(),
                    artifacts: artifacts.clone(),
                },
            ));
        }
        Ok(answers)
    }

    fn answers(&self) -> Result<BTreeMap<String, Answer>, String> {
        let mut answers = BTreeMap::new();
        for unit in &self.request.units {
            let about = |wanted: fn(Kind) -> bool| -> Vec<&Claim> {
                self.request.claims.iter().filter(|claim| claim.units[0] == unit.name && wanted(claim.kind)).collect()
            };
            if about(|_| true).is_empty() {
                continue;
            }
            let checked = self.checked(unit)?;
            for claim in about(|kind| kind == Kind::Checks) {
                answers.insert(claim.name.clone(), self.checks(unit, claim, &checked)?);
            }
            let alone = about(|kind| matches!(kind, Kind::Safety | Kind::Postcondition | Kind::PostconditionIfReturns));
            if !alone.is_empty() {
                answers.extend(self.models(unit, &alone, &checked)?);
            }
            for claim in about(|kind| kind == Kind::Equality) {
                answers.extend(self.models(unit, &[claim], &checked)?);
            }
        }
        Ok(answers)
    }
}

/// What an equality states, so that it stands for itself. The specification is the promise, so its place and digest are in it.
/// The model of the other side is an input: an edit there can break the claim, but makes no new one.
fn agreement(unit: &Unit, other: Option<&Unit>, spec: &str, hash: &str) -> String {
    let short = unit.symbol.rsplit('.').next().unwrap_or_default();
    let with = other
        .map(|other| format!(", where Cpp.{} is {} of {}", other.symbol.rsplit("::").next().unwrap_or_default(), other.symbol, other.source))
        .unwrap_or_default();
    format!("{} returns the result of Spec.{short} of {spec} (SHA-256 {hash}) for every admitted input{with}", unit.symbol)
}

/// Blood proves for the machine that it runs on, so Box answers for no other.
fn target() -> String {
    format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS)
}

/// What stands behind the program of Blood: the image if it is Box's script for a container, and the whole unpacked toolchain
/// otherwise. A Blood of another form can't be identified.
fn behind(blood: &Path) -> Result<Value, String> {
    let folder = blood.parent().ok_or("Box can't name the folder of Blood.")?;
    let mut image = blood.as_os_str().to_owned();
    image.push(".image");
    if let Ok(id) = std::fs::read_to_string(&image) {
        let id = id.trim();
        let hex = id.strip_prefix("sha256:").filter(|hex| hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()));
        return hex.map(|_| json!({"name": "blood", "image": id, "measured_by": ENGINE})).ok_or_else(|| "The image of Blood has no digest.".into());
    }
    if !folder.join("blood-dev").is_file() {
        return Err("Box can't identify this Blood. It needs the unpacked toolchain or the program that linux-blood.sh made.".into());
    }
    let mut all = String::new();
    for (path, digest) in box_antt::inventory(folder)? {
        all.push_str(&format!("{digest}  {path}\n"));
    }
    Ok(json!({"name": "blood", "sha256": check::sha256(all.as_bytes()), "measured_by": ENGINE}))
}

/// How a run went, for the line on the standard output. Only this has an absolute path.
struct Ran {
    exit: u8,
    toolchain: PathBuf,
    changed: Vec<String>,
}

impl Ran {
    fn line(&self) -> Value {
        json!({"format": RUN, "exit": self.exit, "roots": {"toolchain:": self.toolchain}, "changed": self.changed})
    }
}

fn answer(request: &Request, out: &Path) -> Result<Ran, String> {
    if request.target != target() {
        return Err(format!("This Box answers for {}, not {}.", target(), request.target));
    }
    let root = request.root.canonicalize().map_err(|error| format!("Box can't find the project: {error}."))?;
    let saved = request.saved.as_ref().map(|saved| box_antt::inventory(saved)).transpose()?;
    let blood = box_antt::blood_path()?;
    let (Some(folder), Some(name)) = (blood.parent(), blood.file_name().and_then(|name| name.to_str())) else {
        return Err("Box can't name the program of Blood.".into());
    };
    let compiler = Compiler { path: format!("toolchain:{name}"), digest: digest(&blood)?, tool: behind(&blood)? };
    std::fs::create_dir(out).map_err(|error| format!("--out has to name a new folder: {error}."))?;
    let work = Work { request, root, out };
    let made = work.identified().and_then(|()| work.answers()).and_then(|answers| publish(&work, &answers, &compiler).map(|()| answers));
    let made = made.and_then(|answers| match digest(&blood)? == compiler.digest && behind(&blood)? == compiler.tool {
        true => Ok((answers, box_antt::inventory(out)?)),
        false => Err("Blood changed during the run.".into()),
    });
    // Without an answer there is no folder either. Box made this one itself.
    let (answers, files) = made.inspect_err(|_| {
        let _ = std::fs::remove_dir_all(out);
    })?;
    let changed = saved.map_or_else(Vec::new, |saved| differing(&saved, &files));
    let exit = if changed.is_empty() { overall(&answers.values().map(|each| each.verdict).collect::<Vec<_>>()) } else { 2 };
    Ok(Ran { exit, toolchain: folder.to_path_buf(), changed })
}

/// Blood as the result names it: its program as an input, and all that stands behind it as a tool.
struct Compiler {
    path: String,
    digest: String,
    tool: Value,
}

fn publish(work: &Work, answers: &BTreeMap<String, Answer>, compiler: &Compiler) -> Result<(), String> {
    let mut inputs = Inputs::new();
    let mut claims = vec![];
    for claim in &work.request.claims {
        let each = answers.get(&claim.name).ok_or("A claim has no answer.")?;
        inputs.extend(each.inputs.clone());
        let paths: Vec<&String> = each.inputs.keys().chain([&compiler.path]).collect();
        let mut row = json!({
            "name": claim.name, "kind": claim.kind.word(), "units": claim.units,
            "statement": each.statement, "given": each.given, "source": each.source, "verdict": each.verdict,
            "inputs": paths, "artifacts": each.artifacts, "why": each.why,
        });
        for (key, value) in &each.more {
            row[*key] = value.clone();
        }
        claims.push(row);
    }
    let mut inputs: Vec<Value> = inputs.iter().map(|(path, (input, digest))| input.record(path, digest)).collect();
    inputs.push(Input::Read.record(&compiler.path, &compiler.digest));
    // Name the kernels only if they ran. They do so in a container, where Box takes their digests before each run.
    let ran = answers.values().flat_map(|each| &each.artifacts).any(|path| path.ends_with("/kernels.log"));
    let mut tools: Vec<Value> = ["antt", "antt-core"]
        .iter()
        .filter(|_| ran)
        .zip(box_antt::KERNEL_DIGESTS)
        .map(|(name, digest)| json!({"name": name, "sha256": digest, "measured_by": ENGINE}))
        .collect();
    tools.push(compiler.tool.clone());
    let result = json!({
        "format": RESULT, "engine": ENGINE, "version": env!("CARGO_PKG_VERSION"), "inputs": inputs, "tools": tools, "claims": claims,
    });
    work.keep("result.json", &result)
}

/// The files that a replay didn't give again byte for byte, or gave beside the saved ones.
fn differing(then: &BTreeMap<String, String>, now: &BTreeMap<String, String>) -> Vec<String> {
    let all: BTreeSet<&String> = then.keys().chain(now.keys()).collect();
    all.into_iter().filter(|name| then.get(*name) != now.get(*name)).cloned().collect()
}

/// Runs a request, writes one line about the run, and gives the exit status: 0 if all is proved, 1 if a claim was answered and isn't, 2 without an answer.
pub fn run(words: &[String]) -> Result<u8, String> {
    let [request, option, out] = words else { return Err("This takes REQUEST.json --out DIR.".into()) };
    if option != "--out" {
        return Err("This takes REQUEST.json --out DIR.".into());
    }
    let text = std::fs::read_to_string(request).map_err(|error| format!("Box can't read {request}: {error}."))?;
    let ran = answer(&Request::read(&text)?, Path::new(out))?;
    println!("{}", ran.line());
    Ok(ran.exit)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> Value {
        json!({
            "format": REQUEST, "engine": "box", "operation": "check", "root": ".", "target": "x86_64-linux",
            "units": [
                {"name": "pair", "source": "words/words.blood", "symbol": "words.pair"},
                {"name": "under", "source": "bridge/under.cpp", "symbol": "FK::under"}
            ],
            "claims": [
                {"name": "pair_checks", "kind": "checks", "units": ["pair"]},
                {"name": "pair_is_under", "kind": "equality", "units": ["pair", "under"], "spec": "bridge/Spec.antt", "proof": "bridge/Proof.antt"}
            ],
            "supplied": [{"unit": "under", "engine": "lox", "report": "/given/lox/report.json", "files": ["/given/lox/Code.antt", "/given/lox/Word.antt"]}]
        })
    }

    #[test]
    fn a_request_has_to_make_sense_before_anything_runs() {
        Request::read(&request().to_string()).unwrap();
        type Change = fn(&mut Value);
        let wrong: [Change; 18] = [
            |r| r["format"] = json!("other"),
            |r| r["engine"] = json!("vox"),
            |r| r["more"] = json!(1),
            |r| r["operation"] = json!("prove"),
            |r| r["operation"] = json!("replay"),
            |r| r["saved"] = json!("old"),
            |r| r["claims"] = json!([]),
            |r| r["claims"][1]["name"] = json!("pair_checks"),
            |r| r["claims"][0]["name"] = json!("../pair"),
            |r| r["claims"][0]["kind"] = json!("terminates"),
            |r| r["claims"][0]["units"] = json!(["under"]),
            |r| r["claims"][0]["units"] = json!(["none"]),
            |r| r["claims"][0]["spec"] = json!("bridge/Spec.antt"),
            |r| r["claims"][1]["units"] = json!(["under", "pair"]),
            |r| r["claims"][1]["spec"] = Value::Null,
            |r| r["supplied"] = json!([]),
            |r| r["supplied"][0]["engine"] = json!("vox"),
            |r| r["supplied"][0]["unit"] = json!("none"),
        ];
        for (index, change) in wrong.iter().enumerate() {
            let mut changed = request();
            change(&mut changed);
            assert!(Request::read(&changed.to_string()).is_err(), "case {index}");
        }
    }

    #[test]
    fn a_manifest_that_isn_t_there_is_an_input() {
        assert!(missing_manifests("words", "words.blood").is_empty());
        assert_eq!(missing_manifests("words", "a/b/c.blood"), ["words/a/b/package.blood", "words/a/package.blood"]);
        assert_eq!(missing_manifests("", "a/c.blood"), ["a/package.blood"]);
    }

    #[test]
    fn a_link_or_a_hidden_package_gets_no_answer() {
        let folder = std::env::temp_dir().join(format!("box-claims-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("a")).unwrap();
        std::fs::write(folder.join("a/b.blood"), "").unwrap();
        std::fs::write(folder.join(".hidden"), "").unwrap();
        assert!(all_listed(&folder).is_ok());
        std::fs::create_dir(folder.join("a/.blood")).unwrap();
        assert!(all_listed(&folder).is_err());
        std::fs::remove_dir(folder.join("a/.blood")).unwrap();
        std::os::unix::fs::symlink("b.blood", folder.join("a/c.blood")).unwrap();
        assert!(all_listed(&folder).is_err());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn an_input_says_how_it_counts() {
        assert_eq!(Input::Read.record("a", "1"), json!({"path": "a", "sha256": "1"}));
        assert_eq!(Input::Absent.record("a", ""), json!({"path": "a", "absent": true}));
        assert_eq!(Input::Listing.record("a", "1"), json!({"path": "a", "listing": ".blood", "sha256": "1"}));
    }

    #[test]
    fn a_listing_has_the_digest_that_rat_takes() {
        let files = ["words.blood", "package.blood"].map(str::to_string);
        assert_eq!(listed(&files), "17287723ede27f40afba68c9c4b377e84dac8f1919d9225387db6a87865430f1");
    }

    #[test]
    fn a_claim_without_an_answer_is_unknown() {
        let request = Request::read(&request().to_string()).unwrap();
        let answer = unanswered(request.unit("pair"), &request.claims[0], None, "Blood refuses the package", Inputs::new());
        assert_eq!((answer.verdict, answer.why.len()), (Verdict::Unknown, 1));
        assert_eq!(overall(&[Verdict::Proved, answer.verdict]), 2);
    }

    #[test]
    fn another_target_gets_no_answer_and_no_folder() {
        let mut changed = request();
        changed["target"] = json!("vax-vms");
        let out = std::env::temp_dir().join(format!("box-claims-target-{}", std::process::id()));
        assert!(answer(&Request::read(&changed.to_string()).unwrap(), &out).is_err());
        assert!(!out.exists());
    }

    #[test]
    fn all_that_stands_behind_blood_is_identified() {
        let folder = std::env::temp_dir().join(format!("box-claims-blood-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("lib")).unwrap();
        let blood = folder.join("blood");
        for file in ["blood", "lib/map.blood"] {
            std::fs::write(folder.join(file), "1").unwrap();
        }
        assert!(behind(&blood).is_err());
        std::fs::write(folder.join("blood-dev"), "1").unwrap();
        let first = behind(&blood).unwrap();
        std::fs::write(folder.join("lib/map.blood"), "2").unwrap();
        assert_ne!(first, behind(&blood).unwrap());
        std::fs::write(folder.join("blood.image"), "latest").unwrap();
        assert!(behind(&blood).is_err());
        let id = format!("sha256:{}", "a".repeat(64));
        std::fs::write(folder.join("blood.image"), format!("{id}\n")).unwrap();
        assert_eq!(behind(&blood).unwrap()["image"], id.as_str());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn no_listed_check_is_no_proof() {
        assert_eq!(sites(None), Verdict::Unknown);
        assert_eq!(sites(Some((0, 0))), Verdict::Unknown);
        assert_eq!(sites(Some((2, 0))), Verdict::Proved);
        assert_eq!(sites(Some((0, 1))), Verdict::Open);
        assert_eq!(sites(Some((2, 1))), Verdict::Open);
    }

    #[test]
    fn a_missing_answer_outweighs_a_bad_one() {
        use Verdict::*;
        assert_eq!(overall(&[Proved, Proved]), 0);
        assert_eq!(overall(&[Proved, Refuted]), 1);
        assert_eq!(overall(&[Proved, Open]), 1);
        assert_eq!(overall(&[Refuted, Unknown]), 2);
        assert_eq!(overall(&[]), 2);
    }

    #[test]
    fn each_kind_reads_its_own_answer() {
        let row: Function = serde_json::from_value(json!({
            "file": "words.blood", "function": "words.pair", "line": 4, "verdict": "refuted", "given": ["(a: u32)"], "why": [],
            "asked": [
                {"text": "entry is defined", "verdict": "proved"},
                {"text": "returns and satisfies ensures { x }", "verdict": "proved"},
                {"text": "result agrees with Spec.pair (AnTT SHA-256 abc, Lox FK::under SHA-256 def)", "verdict": "refuted"}
            ]
        }))
        .unwrap();
        let list = json!([{"theorem": "safe"}, {"theorem": "post"}, {"theorem": "exact"}]);
        let answer = |kind, records: &Value| modelled(kind, &row, records).map(|(verdict, _, record)| (verdict, record["theorem"].clone()));
        assert_eq!(answer(Kind::Safety, &list), Some((Verdict::Proved, json!("safe"))));
        assert_eq!(answer(Kind::Postcondition, &list), Some((Verdict::Proved, json!("post"))));
        assert_eq!(answer(Kind::Equality, &list), Some((Verdict::Refuted, json!("exact"))));
        assert_eq!(answer(Kind::Checks, &list), None);
        // The conditional claim never comes from a question that wasn't asked for it, except for a loop.
        assert_eq!(answer(Kind::PostconditionIfReturns, &list), None);
        let embedded = json!({"path": "embedded", "embedded": [{"theorem": "safe"}, {"theorem": "post"}], "specification": "open"});
        assert_eq!(answer(Kind::Postcondition, &embedded), Some((Verdict::Proved, json!("post"))));
        assert_eq!(answer(Kind::Equality, &embedded), Some((Verdict::Refuted, Value::Null)));
    }

    #[test]
    fn the_conditional_postcondition_stands_for_itself() {
        let row = |asked: Value| -> Function {
            serde_json::from_value(json!({"file": "w.blood", "function": "w.f", "line": 1, "verdict": "open", "given": [], "why": [], "asked": asked})).unwrap()
        };
        let list = json!([{"theorem": "safe"}, {"theorem": "post"}, {"theorem": "returned"}]);
        let own = format!("{}ensures {{ x }}", box_antt::RETURNING);
        let ask = |kind, row: &Function| modelled(kind, row, &list).map(|(v, text, r)| (v, if_returned(&text), r["theorem"].clone()));
        let of = |post: &str, returned: &str| {
            row(
                json!([{"text": "entry", "verdict": "refuted"}, {"text": "returns and satisfies ensures { x }", "verdict": post}, {"text": own, "verdict": returned}]),
            )
        };
        let kind = Kind::PostconditionIfReturns;
        assert_eq!(ask(kind, &of("refuted", "proved")), Some((Verdict::Proved, own.clone(), json!("returned"))));
        assert_eq!(ask(kind, &of("refuted", "refuted")), Some((Verdict::Refuted, own.clone(), json!("returned"))));
        assert_eq!(ask(kind, &of("proved", "open")), Some((Verdict::Proved, own.clone(), json!("post"))));
        assert_eq!(ask(kind, &of("refuted", "open")), Some((Verdict::Open, own.clone(), json!("returned"))));
        // A loop answers this claim alone, never the stronger one.
        let turns = row(json!([{"text": "entry", "verdict": "proved"}, {"text": "satisfies ensures { x } whenever it returns", "verdict": "proved"}]));
        assert_eq!(ask(kind, &turns), Some((Verdict::Proved, own.clone(), json!("post"))));
        assert!(modelled(Kind::Postcondition, &turns, &list).is_none());
        assert_eq!(serde_json::from_value::<Kind>(json!("postcondition-if-returns")).unwrap(), kind);
        assert_eq!(kind.word(), "postcondition-if-returns");
    }

    #[test]
    fn a_path_stays_inside_the_project() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).canonicalize().unwrap();
        assert_eq!(named(&root, &inside(&root, "src/claims.rs").unwrap()).unwrap(), "src/claims.rs");
        for path in ["", "../README.md", "src/../Cargo.toml", "/etc/hosts", "src", "src/none.rs", "src\\claims.rs"] {
            assert!(inside(&root, path).is_err(), "{path}");
        }
    }

    #[test]
    fn an_equality_names_its_specification() {
        let request = Request::read(&request().to_string()).unwrap();
        let (pair, under) = (request.unit("pair"), request.unit("under"));
        let first = agreement(pair, Some(under), "bridge/Spec.antt", "aa");
        assert!(first.contains("words.pair") && first.contains("Cpp.under is FK::under of bridge/under.cpp"), "{first}");
        assert!(first.contains("bridge/Spec.antt (SHA-256 aa)"), "{first}");
        assert_ne!(first, agreement(pair, Some(under), "bridge/Spec.antt", "bb"));
    }

    #[test]
    fn a_replay_needs_every_file_and_no_other() {
        let record = |all: &[(&str, &str)]| all.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<BTreeMap<_, _>>();
        let then = record(&[("a", "1"), ("b", "2")]);
        assert!(differing(&then, &then).is_empty());
        for now in [record(&[("a", "1")]), record(&[("a", "1"), ("b", "3")]), record(&[("a", "1"), ("b", "2"), ("c", "4")])] {
            assert_eq!(differing(&then, &now).len(), 1);
            assert_eq!(differing(&then, &now), differing(&now, &then));
        }
    }
}
