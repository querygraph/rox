//! `box check` and `box contracts`: what Blood proved, for a person or an editor, and whether each function's contract is the
//! one that somebody approved.
//!
//! A contract in Blood is a function's `requires` and `ensures`. Blood checks them while the program runs, so whoever deletes
//! an `ensures` deletes a check. That is why a person approves a contract, and a build holds the code to what was approved.

mod reconcile;
pub use reconcile::Reconciliation;

use crate::Unavailable;
use crate::blood::Blood;
use crate::package::Package;
use crate::verdicts::{self, Beside, Found, Outcome, TOOL};
use grotto_verdicts::Function;
use grotto_verdicts::approved::{self, Approval};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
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
    Ok(review(Some(path), package, now, false)?.0)
}

/// A strict review covers every stated contract and admits no unchecked entries.
#[derive(Clone, Debug)]
pub struct Required {
    pub missing: Vec<(String, String)>,
}

impl Required {
    pub fn passed(&self, approvals: &[Approval]) -> bool {
        !approvals.is_empty() && self.missing.is_empty() && approvals.iter().all(|a| a.standing == approved::Standing::Approved)
    }

    fn report(&self, approvals: &[Approval]) -> Value {
        let missing: Vec<_> = self.missing.iter().map(|(file, function)| json!({"file": file, "function": function})).collect();
        json!({"passed": self.passed(approvals), "empty": approvals.is_empty(), "missing": missing})
    }
}

fn review(path: Option<&Path>, package: &Package, now: &Digests, strict: bool) -> Result<(Vec<Approval>, Option<Required>), Unavailable> {
    let Some(path) = path else {
        if strict {
            return Err(Unavailable("A strict review needs a file of approved contracts.".into()));
        }
        return Ok((vec![], None));
    };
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
    let approvals = approved::compare(&text, TOOL, digest, elsewhere).map_err(|why| Unavailable(format!("{name} {why}")))?;
    let required = if strict {
        let mut listed = BTreeSet::new();
        for entry in &approvals {
            if let Some(file) = own(&entry.file)
                && !listed.insert((file, entry.function.clone()))
            {
                return Err(Unavailable(format!("{name} names the same contract twice.")));
            }
        }
        Some(Required { missing: now.keys().filter(|key| !listed.contains(*key)).cloned().collect() })
    } else {
        None
    };
    Ok((approvals, required))
}

fn approval_rows(approvals: &[Approval]) -> Vec<Value> {
    approvals.iter().map(|each| json!({"file": each.file, "function": each.function, "standing": each.standing.word()})).collect()
}

fn holds(approvals: &[Approval], required: Option<&Required>) -> bool {
    match required {
        Some(review) => review.passed(approvals),
        None => approvals.iter().all(|each| each.standing.holds()),
    }
}

/// What a check of a package gave.
#[derive(Clone, Debug)]
pub struct Checked {
    pub outcome: Outcome,
    /// The files that it is about, as `sources` gives them.
    pub sources: BTreeMap<String, String>,
    /// How each approved contract stands, if a file of them was given.
    pub approvals: Vec<Approval>,
    pub required: Option<Required>,
}

impl Checked {
    /// Include the compiler's ordered site inventory, even for functions
    /// where the only answer is why there is no usable list.
    pub fn site_report(&self) -> Value {
        let mut report = self.report();
        for (i, (each, beside)) in self.outcome.verdicts.functions.iter().zip(&self.outcome.beside).enumerate() {
            let status = match &beside.sites {
                Some(_) if beside.checks.is_some() => "listed",
                Some(_) => "unsupported",
                None if self.outcome.said.is_some() => "not_checked",
                None => "not_listed",
            };
            let reason = each.why.first().filter(|_| status != "listed");
            let items = beside.sites.as_ref().map(|sites| {
                let mut stops = beside.stops.iter();
                sites
                    .iter()
                    .enumerate()
                    .map(|(index, site)| {
                        let mut item = json!(site);
                        item["index"] = json!(index);
                        item["status"] = json!(if status != "listed" {
                            "unknown"
                        } else if site.proved {
                            "proved"
                        } else {
                            "retained"
                        });
                        item["stop"] = json!(if site.proved { None } else { stops.next() });
                        item
                    })
                    .collect::<Vec<_>>()
            });
            report["functions"][i]["compiler_sites"] = json!({
                "status":status, "reason":reason, "needs":beside.needs, "items":items,
            });
        }
        report
    }

    /// 0 if Blood's prover read every function and proved every check that it lists, and no approved contract has changed
    /// or gone. 1 if not, and 2 if Blood gave no answer.
    pub fn status(&self) -> u8 {
        let held = holds(&self.approvals, self.required.as_ref());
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
        let one = |(each, beside): (&Function, &Beside)| {
            json!({
                "file": each.file, "function": each.function, "sentence": beside.sentence, "promise": beside.promise,
                "stops": beside.stops, "checks": beside.checks,
            })
        };
        let functions: Vec<Value> = outcome.verdicts.functions.iter().zip(&outcome.beside).map(one).collect();
        let mut report = json!({
            "format": FORMAT,
            "blood": outcome.blood,
            "sources": self.sources,
            "said": outcome.said,
            "verdicts": outcome.verdicts,
            "functions": functions,
            "approvals": approval_rows(&self.approvals),
        });
        if let Some(required) = &self.required {
            report["review"] = required.report(&self.approvals);
        }
        report
    }
}

/// Checks the package in a folder, and compares its contracts with those in a file of approved rules if one is given.
///
/// Blood reads the files by itself. So Box looks at them before and after, and has no answer if they aren't the same then.
pub fn check(blood: &dyn Blood, folder: &Path, approved: Option<&Path>) -> Result<Checked, Unavailable> {
    check_with_review(blood, folder, approved, false)
}

pub fn check_with_review(blood: &dyn Blood, folder: &Path, approved: Option<&Path>, strict: bool) -> Result<Checked, Unavailable> {
    let package = Package::read(folder)?;
    let before = sources(&package)?;
    let outcome = verdicts::of(blood, &package)?;
    let stated =
        outcome.verdicts.functions.iter().zip(&outcome.beside).map(|(each, beside)| (each.file.as_str(), each.function.as_str(), beside.promise.clone()));
    let (approvals, required) = review(approved, &package, &digests(stated), strict)?;
    if sources(&Package::read(folder)?)? != before {
        return Err(Unavailable("The package's files changed while Box and Blood read them. Check again.".to_string()));
    }
    Ok(Checked { outcome, sources: before, approvals, required })
}

/// The functions of a package with their contracts, and how each approved one stands. This asks Blood nothing.
pub fn contracts(folder: &Path, approved: Option<&Path>) -> Result<(Vec<Found>, Vec<Approval>), Unavailable> {
    let inventory = inventory(folder, approved, false)?;
    Ok((inventory.found, inventory.approvals))
}

/// The saved source and every function with a body, including those with no contract.
pub struct Inventory {
    unit: String,
    sources: BTreeMap<String, String>,
    pub found: Vec<Found>,
    pub approvals: Vec<Approval>,
    pub required: Option<Required>,
    pub reconciliation: Option<Reconciliation>,
}

impl Inventory {
    pub fn status(&self) -> u8 {
        if self.reconciliation.as_ref().is_some_and(|r| !r.complete) {
            return 2;
        }
        u8::from(!holds(&self.approvals, self.required.as_ref()))
    }

    /// Compare the saved review inventory to an independent compiler map.
    pub fn reconcile(&mut self, folder: &Path, blood: &dyn Blood) -> Result<(), Unavailable> {
        self.reconciliation = None;
        let package = Package::read(folder)?;
        if self.sources != sources(&package)? {
            return Err(Unavailable("The package changed since the inventory. Read it again.".into()));
        }
        let result = reconcile::compare(&package, &self.found, blood);
        if self.sources != sources(&Package::read(folder)?)? {
            return Err(Unavailable("The package changed during reconciliation. Read it again.".into()));
        }
        self.reconciliation = Some(result);
        Ok(())
    }

    pub fn report(&self) -> Value {
        let functions: Vec<_> = self
            .found
            .iter()
            .map(|f| {
                json!({
                    "file": f.file, "line": f.declared.line, "function": f.name, "promise": f.promise(),
                })
            })
            .collect();
        let mut report = json!({
            "format": "box-contracts-1", "tool": TOOL, "proof": false, "unit": self.unit,
            "sources": self.sources, "functions": functions, "approvals": approval_rows(&self.approvals),
        });
        if let Some(comparison) = &self.reconciliation {
            report["reconciliation"] = json!(comparison);
        }
        if let Some(required) = &self.required {
            report["review"] = required.report(&self.approvals);
        }
        report
    }
}

pub fn inventory(folder: &Path, approved: Option<&Path>, strict: bool) -> Result<Inventory, Unavailable> {
    let package = Package::read(folder)?;
    let before = sources(&package)?;
    let found = verdicts::scan(&package)?;
    let stated = found.iter().map(|each| (each.file.as_str(), each.name.as_str(), each.promise()));
    let (approvals, required) = review(approved, &package, &digests(stated), strict)?;
    if sources(&Package::read(folder)?)? != before {
        return Err(Unavailable("The package's files changed while Box read them. Read them again.".to_string()));
    }
    Ok(Inventory { unit: package.unit(), sources: before, found, approvals, required, reconciliation: None })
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
