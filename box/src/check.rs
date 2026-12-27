//! `box check` and `box contracts`: what Blood proved, for a person or an editor, and whether each function's contract is the
//! one that somebody approved.
//!
//! A contract in Blood is a function's `requires` and `ensures`. Blood checks them while the program runs, so whoever deletes
//! an `ensures` deletes a check. That is why a person approves a contract, and a build holds the code to what was approved.

use crate::Unavailable;
use crate::blood::Blood;
use crate::package::Package;
use crate::verdicts::{self, Beside, Found, Outcome, TOOL};
use grotto_verdicts::Function;
use grotto_verdicts::approved::{self, Approval};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::Path;

/// The name of the form that `box check --json` writes.
pub const FORMAT: &str = "box-check-1";

pub fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The SHA-256 of each Blood file of a package as it is saved, tests too, by its path from the package's folder.
pub fn sources(package: &Package) -> Result<BTreeMap<String, String>, Unavailable> {
    let hashed = |file: &String| match std::fs::read(package.folder.join(file)) {
        Ok(bytes) => Ok((file.clone(), sha256(&bytes))),
        Err(error) => Err(Unavailable(format!("Box can't read {file}: {error}."))),
    };
    package.files.iter().map(hashed).collect()
}

/// The digest of each contract that a package states now, by the function's file and its name.
pub type Digests = BTreeMap<(String, String), String>;

/// The digests of the contracts of some functions. Each comes as its file, its name and its contract, if it states one.
fn digests<'a>(all: impl Iterator<Item = (&'a str, &'a str, Option<Value>)>) -> Digests {
    all.filter_map(|(file, name, promise)| Some(((file.to_string(), name.to_string()), promise?["digest"].as_str()?.to_string()))).collect()
}

/// How each contract in a file of approved rules stands against a package. `now` has the contracts that the package states.
///
/// The file names each source by its path from the file's own folder. A source that exists and isn't one of the package's own
/// files that are no tests is no part of what Box read, so its contracts aren't compared, and Box says so.
pub fn compare(path: &Path, package: &Package, now: &Digests) -> Result<Vec<Approval>, Unavailable> {
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let text = std::fs::read_to_string(path).map_err(|error| Unavailable(format!("Box can't read {}: {error}.", path.display())))?;
    let real = |path: &Path| std::fs::canonicalize(path).map_err(|error| Unavailable(format!("Box can't find {}: {error}.", path.display())));
    let (beside, folder) = (real(path)?.parent().map(Path::to_path_buf).unwrap_or_default(), real(&package.folder)?);
    // The one of the package's own files that a rule means. A link is followed, so that a file is known by where it is.
    let own = |file: &str| {
        let source = beside.join(file);
        let source = std::fs::canonicalize(&source).unwrap_or(source);
        let inside = source.strip_prefix(&folder).ok()?.components().map(|part| part.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
        package.own().find(|own| **own == inside).cloned()
    };
    let digest = |file: &str, function: &str| now.get(&(own(file)?, function.to_string())).cloned();
    let elsewhere = |file: &str| beside.join(file).exists() && own(file).is_none();
    approved::compare(&text, TOOL, digest, elsewhere).map_err(|why| Unavailable(format!("{name} {why}")))
}

/// What a check of a package gave.
#[derive(Clone, Debug)]
pub struct Checked {
    pub outcome: Outcome,
    /// The files that it is about, as `sources` gives them.
    pub sources: BTreeMap<String, String>,
    /// How each approved contract stands, if a file of them was given.
    pub approvals: Vec<Approval>,
}

impl Checked {
    /// 0 if Blood's prover read every function and proved every check that it lists, and no approved contract has changed
    /// or gone. 1 if not, and 2 if Blood gave no answer.
    pub fn status(&self) -> u8 {
        let held = self.approvals.iter().all(|each| each.standing.holds());
        if self.outcome.status == 0 && !held { 1 } else { self.outcome.status }
    }

    /// All of it for another program, as `box-check-1`. An editor shows this, and compares `sources` with the files that it shows.
    ///
    /// `verdicts` is a whole report of the form `verdicts-1`. `functions` has one entry for each function of it, in the same
    /// order: the verdict in one line, the contract that a person can approve, if the function states one, and in `stops`
    /// which of the function's reasons, counted from 0, name a check that stays in the program and can stop it there.
    /// `said` has what went wrong if Blood refused the package or gave no answer, and `approvals` has how each approved
    /// contract stands, if a file of them was given.
    pub fn report(&self) -> Value {
        let outcome = &self.outcome;
        let one = |(each, beside): (&Function, &Beside)| json!({"file": each.file, "function": each.function, "sentence": beside.sentence, "promise": beside.promise, "stops": beside.stops});
        let functions: Vec<Value> = outcome.verdicts.functions.iter().zip(&outcome.beside).map(one).collect();
        let approvals: Vec<Value> =
            self.approvals.iter().map(|each| json!({"file": each.file, "function": each.function, "standing": each.standing.word()})).collect();
        json!({
            "format": FORMAT,
            "blood": outcome.blood,
            "sources": self.sources,
            "said": outcome.said,
            "verdicts": outcome.verdicts,
            "functions": functions,
            "approvals": approvals,
        })
    }
}

/// Checks the package in a folder, and compares its contracts with those in a file of approved rules if one is given.
///
/// Blood reads the files by itself. So Box looks at them before and after, and has no answer if they aren't the same then.
pub fn check(blood: &dyn Blood, folder: &Path, approved: Option<&Path>) -> Result<Checked, Unavailable> {
    let package = Package::read(folder)?;
    let before = sources(&package)?;
    let outcome = verdicts::of(blood, &package)?;
    let stated =
        outcome.verdicts.functions.iter().zip(&outcome.beside).map(|(each, beside)| (each.file.as_str(), each.function.as_str(), beside.promise.clone()));
    let approvals = match approved {
        Some(path) => compare(path, &package, &digests(stated))?,
        None => vec![],
    };
    if sources(&Package::read(folder)?)? != before {
        return Err(Unavailable("The package's files changed while Box and Blood read them. Check again.".to_string()));
    }
    Ok(Checked { outcome, sources: before, approvals })
}

/// The functions of a package with their contracts, and how each approved one stands. This asks Blood nothing.
pub fn contracts(folder: &Path, approved: Option<&Path>) -> Result<(Vec<Found>, Vec<Approval>), Unavailable> {
    let package = Package::read(folder)?;
    let before = sources(&package)?;
    let found = verdicts::scan(&package)?;
    let stated = found.iter().map(|each| (each.file.as_str(), each.name.as_str(), each.promise()));
    let approvals = match approved {
        Some(path) => compare(path, &package, &digests(stated))?,
        None => vec![],
    };
    if sources(&Package::read(folder)?)? != before {
        return Err(Unavailable("The package's files changed while Box read them. Read them again.".to_string()));
    }
    Ok((found, approvals))
}

/// How an approved contract stands, in a sentence.
pub fn standing(each: &Approval) -> String {
    let words = match each.standing {
        approved::Standing::Approved => "is the one that was approved",
        approved::Standing::Changed => "isn't the one that was approved",
        approved::Standing::Gone => "was approved and is gone",
        approved::Standing::NotChecked => "wasn't compared, because its file is no part of what Box read of this package",
    };
    format!("The contract of `{}` in {} {words}.", each.function, each.file)
}
