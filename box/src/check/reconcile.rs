//! Compare the source inventory with a second reader. Only Blood's map can
//! supply a name that Box missed. The map makes no statement about clauses.

use super::{Found, Package, sha256};
use crate::blood::{self, Blood, LIMIT};
use crate::verdicts;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::{fs, io};

type Key = (String, String);

#[derive(Serialize)]
pub struct Reconciliation {
    pub complete: bool,
    compiler: Option<Value>,
    problem: Option<String>,
    source_count: usize,
    compiler_count: Option<usize>,
    matched: usize,
    declarations: Vec<Declaration>,
}

#[derive(Serialize)]
struct Declaration {
    file: String,
    qualified: String,
    function: Option<String>,
    line: Option<u64>,
    status: &'static str,
    reason: Option<String>,
    clauses: Vec<Value>,
}

impl Reconciliation {
    pub fn summary(&self) -> String {
        if let Some(why) = &self.problem {
            return format!("Box couldn't compare the declarations with Blood. {why}");
        }
        let mut report = format!("Box and Blood agree on {} declarations.", self.matched);
        for row in &self.declarations {
            if let Some(reason) = &row.reason {
                report.push_str(&format!("\n{} in {}. {reason}", row.function.as_ref().unwrap_or(&row.qualified), row.file));
            }
        }
        report
    }
}

struct Map {
    identity: Value,
    counts: BTreeMap<Key, usize>,
}

fn lock_digest(package: &Package) -> Result<Option<String>, String> {
    let path = package.folder.join("package.lock");
    let failed = |error: io::Error| format!("Box couldn't read package.lock. {error}");
    match fs::symlink_metadata(&path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(failed(error)),
        Ok(meta) if !meta.is_file() => Err("Box expected a regular file for package.lock.".into()),
        Ok(_) => fs::read(path).map(|bytes| Some(sha256(&bytes))).map_err(failed),
    }
}

/// A failed check, a partial response or a changed compiler invalidates the
/// entire comparison. Never substitute an empty map on any of these paths.
fn read(package: &Package, blood: &dyn Blood) -> Result<Map, String> {
    let lock = lock_digest(package)?;
    let version = || verdicts::tried(blood).map_err(|why| why.said);
    let before = version()?;
    let store = tempfile::tempdir().map_err(|e| format!("Box couldn't make a temporary Blood store. {e}"))?;
    let path = store.path().to_str().ok_or("The Blood store needs a UTF-8 path.")?;
    let ask = |request: &[&str]| {
        let mut words = vec!["--db", path, "--json"];
        words.extend_from_slice(request);
        let answer = blood.ask(&words, LIMIT).map_err(|why| why.said(request))?;
        if answer.status != 0 {
            let said = blood::start(if answer.err.is_empty() { &answer.out } else { &answer.err });
            return Err(format!("Blood {} exited with status {}. {said}", request[0], answer.status));
        }
        Ok(answer.out)
    };
    let check: Value = serde_json::from_str(&ask(&["check", "."])?).map_err(|_| "Blood gave no readable check report.")?;
    let hash = |word: &str| word.len() == 64 && word.bytes().all(|b| b.is_ascii_hexdigit());
    if check["ok"] != true
        || check["stage"] != "check"
        || check["head"] != check["evaluated"]
        || !["head", "bindings", "roots"].iter().all(|key| check[key].as_str().is_some_and(hash))
    {
        return Err("Blood did not confirm a successful check of this source.".into());
    }
    let raw = ask(&["map", ".", "--kind=fn", "--names", "--all"])?;
    let malformed = "Blood returned an unreadable function map.";
    let rows: Vec<Value> = serde_json::from_str(&raw).map_err(|_| malformed)?;
    let mut counts = BTreeMap::new();
    for row in rows {
        let name = row["name"].as_str().filter(|s| !s.is_empty()).ok_or(malformed)?;
        let path = row["file"].as_str().filter(|s| !s.is_empty()).ok_or(malformed)?;
        if row["kind"] != "fn" {
            return Err(malformed.into());
        }
        if let Some(file) = package.has(path) {
            *counts.entry((file.clone(), name.to_owned())).or_default() += 1;
        }
    }
    if version()? != before {
        return Err("Blood's version changed during reconciliation.".into());
    }
    if lock_digest(package)? != lock {
        return Err("The package lock changed during reconciliation.".into());
    }
    let identity = json!({
        "version": before, "head": check["head"], "bindings": check["bindings"], "roots": check["roots"],
        "map_sha256": sha256(raw.as_bytes()), "package_lock_sha256": lock,
    });
    Ok(Map { identity, counts })
}

fn clauses(f: &Found) -> Vec<Value> {
    f.clauses
        .iter()
        .enumerate()
        .map(|(index, (clause, line))| {
            json!({
                "index": index, "kind": if clause.is_requires() { "requires" } else { "ensures" },
                "text": clause.said, "line": line, "start_byte": clause.at, "end_byte": clause.end,
            })
        })
        .collect()
}

pub(super) fn compare(package: &Package, found: &[Found], blood: &dyn Blood) -> Reconciliation {
    let mut groups: BTreeMap<Key, Vec<&Found>> = BTreeMap::new();
    for f in found {
        groups.entry((f.file.clone(), f.declared.full())).or_default().push(f);
    }
    let (compiler, problem, counts) = match read(package, blood) {
        Ok(map) => (Some(map.identity), None, map.counts),
        Err(why) => (None, Some(why), BTreeMap::new()),
    };
    for key in counts.keys() {
        groups.entry(key.clone()).or_default();
    }
    let compiler_count = compiler.as_ref().map(|_| counts.values().sum());
    let mut matched = 0;
    let mut declarations = vec![];
    for (key, group) in groups {
        let n = counts.get(&key).copied().unwrap_or(0);
        let (file, qualified) = key;
        // There is no ordering relationship between two readers' duplicates.
        // Show their multiplicity without guessing which declaration matches.
        let (status, reason) = if problem.is_some() {
            ("not_checked", problem.clone())
        } else if n > 1 || group.len() > 1 {
            ("ambiguous", Some(format!("Box lists {} and Blood lists {n} with this file and name.", group.len())))
        } else if group.is_empty() {
            ("missing_from_box", Some("Blood lists this name and Box found no declaration with a body.".into()))
        } else if n == 0 {
            if let Some(holder) = &group[0].declared.inside {
                ("unsupported", Some(format!("Blood lists no separate function with this name for the {} member.", holder.kind)))
            } else {
                ("missing_from_compiler", Some("Blood lists no function with this file and name.".into()))
            }
        } else {
            matched += 1;
            ("matched", None)
        };
        for i in 0..group.len().max(n) {
            let f = group.get(i);
            declarations.push(Declaration {
                file: file.clone(),
                qualified: qualified.clone(),
                function: f.map(|f| f.name.clone()),
                line: f.map(|f| f.declared.line),
                status,
                reason: reason.clone(),
                clauses: f.map(|f| clauses(f)).unwrap_or_default(),
            });
        }
    }
    Reconciliation {
        complete: compiler_count == Some(matched) && matched == found.len(),
        compiler,
        problem,
        source_count: found.len(),
        compiler_count,
        matched,
        declarations,
    }
}
