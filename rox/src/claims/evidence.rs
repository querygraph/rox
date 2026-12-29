//! Rat checks proofs and provenance. Rox refuses to present a different
//! selection, snapshot or set of artifacts as the answer to its request.
use super::project::{Claim, Project, relative};
use crate::rules::sha256;
use grotto_verdicts::Verdict;
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Deserialize)]
pub(super) struct Run {
    format: String,
    pub operation: String,
    pub selection: Vec<String>,
    pub exit: u8,
    pub claims: Vec<Step>,
    problems: Vec<Value>,
    evidence: Option<File>,
}

#[derive(Deserialize)]
pub(super) struct Step {
    name: String,
    pub run: String,
}

#[derive(Deserialize)]
struct File {
    path: String,
    sha256: String,
}

#[derive(Deserialize)]
pub(super) struct Evidence {
    format: String,
    manifest: String,
    selection: Vec<String>,
    inputs: Vec<Input>,
    artifacts: Vec<File>,
    tools: Vec<Value>,
    calls: Vec<Value>,
    pub claims: Vec<Answer>,
}

#[derive(Deserialize)]
struct Input {
    path: String,
    sha256: Option<String>,
    listing: Option<String>,
    #[serde(default)]
    absent: bool,
}

#[derive(Deserialize)]
pub(super) struct Answer {
    pub name: String,
    pub owner: String,
    pub kind: String,
    pub units: Vec<String>,
    pub statement: String,
    pub given: Vec<String>,
    pub source: Source,
    pub verdict: Verdict,
    pub checkers: Vec<String>,
    pub witness: Option<Witness>,
    pub counts: Option<Counts>,
    pub returns: Option<String>,
    pub theorem: Option<String>,
    #[serde(default)]
    pub why: Vec<Value>,
    inputs: Vec<String>,
    artifacts: Vec<String>,
    tools: Vec<String>,
}

#[derive(Deserialize)]
pub(super) struct Counts {
    pub proved: u64,
    pub remaining: u64,
}

#[derive(Deserialize)]
pub(super) struct Source {
    pub file: String,
    pub line: Option<u64>,
}

#[derive(Deserialize)]
pub(super) struct Witness {
    pub inputs: BTreeMap<String, String>,
    pub results: Option<BTreeMap<String, String>>,
    #[serde(default)]
    pub traps: bool,
    pub checked_by: Vec<String>,
}

fn digest(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

pub(super) fn read(root: &Path, file: &str) -> Result<Vec<u8>, String> {
    if !relative(file) {
        return Err(format!("Invalid relative path {file:?}."));
    }
    let mut path = root.to_owned();
    for name in file.split('/') {
        path.push(name);
        let entry = path.symlink_metadata().map_err(|e| format!("{file}: {e}"))?;
        if !(entry.is_dir() || entry.is_file()) {
            return Err(format!("Expected a regular file inside the snapshot: {file}."));
        }
    }
    std::fs::read(&path).map_err(|e| format!("{file}: {e}"))
}

pub(super) fn source<'a>(root: &'a Path, overlay: Option<&'a Path>, file: &str) -> Result<&'a Path, String> {
    if let Some(dir) = overlay {
        match dir.join(file).symlink_metadata() {
            Ok(_) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(format!("{file}: {e}")),
        }
    }
    Ok(root)
}

impl Run {
    pub fn validate(&self, operation: &str, selected: &[&Claim], exit: u8) -> Result<(), String> {
        if self.format != "rat-claims-1"
            || self.operation != operation
            || self.exit != exit
            || exit > 2
            || !self.selection.iter().eq(selected.iter().map(|c| &c.name))
        {
            return Err("Rat answered a different request, selection or exit status.".into());
        }
        if !self.problems.is_empty() || self.claims.iter().any(|step| step.run == "stale") {
            return Err(format!("No current evidence for this selection. Rat reported {}", Value::Array(self.problems.clone())));
        }
        if !self.claims.iter().map(|step| &step.name).eq(&self.selection)
            || self
                .claims
                .iter()
                .any(|step| !matches!((operation, step.run.as_str()), ("check", "fresh" | "reused") | ("prove", "fresh") | ("replay", "replayed")))
        {
            return Err("Rat omitted, duplicated or misidentified a run for a selected claim.".into());
        }
        Ok(())
    }

    pub fn load(&self, dir: &Path) -> Result<Value, String> {
        let file = self.evidence.as_ref().ok_or("Rat returned no evidence reference.")?;
        if file.path != "evidence.json" && Path::new(&file.path) != dir.join("evidence.json") {
            return Err("Rat named a different evidence file.".into());
        }
        let bytes = read(dir, "evidence.json")?;
        if sha256(&bytes) != file.sha256 {
            return Err("The evidence digest differs from the one Rat returned.".into());
        }
        let record: Value = serde_json::from_slice(&bytes).map_err(|e| format!("evidence.json: {e}"))?;
        if record.get("example").is_some() {
            return Err("A hand-written example cannot serve as a live proof.".into());
        }
        Ok(record)
    }
}

fn unique<'a>(values: impl Iterator<Item = &'a str>) -> Result<BTreeSet<&'a str>, String> {
    let mut seen = BTreeSet::new();
    for v in values {
        if v.trim().is_empty() || !seen.insert(v) {
            return Err(format!("Missing or repeated evidence name {v:?}."));
        }
    }
    Ok(seen)
}

impl Evidence {
    pub fn validate(&self, project: &Project, run: &Run, selected: &[&Claim], manifest: &str) -> Result<(), String> {
        if self.format != "evidence-1" || self.manifest != "rox.toml" || self.selection != run.selection || self.claims.len() != selected.len() {
            return Err("Evidence does not cover the requested claims exactly once.".into());
        }
        let inputs = unique(self.inputs.iter().map(|i| i.path.as_str()))?;
        let artifacts = unique(self.artifacts.iter().map(|a| a.path.as_str()))?;
        let tools = unique(self.tools.iter().map(|t| t["name"].as_str().unwrap_or_default()))?;
        if self.calls.is_empty() || self.calls.iter().any(|call| call["target"].as_str().is_none_or(str::is_empty)) {
            return Err("Missing per-engine build target.".into());
        }
        if !self.inputs.iter().any(|i| i.path == "rox.toml" && i.sha256.as_deref() == Some(&sha256(manifest.as_bytes()))) {
            return Err("The evidence is for a different rox.toml.".into());
        }
        for input in &self.inputs {
            let path = &input.path;
            if !(relative(path) || path == "." && input.listing.is_some())
                || (input.absent && (input.sha256.is_some() || input.listing.is_some()))
                || (!input.absent && !input.sha256.as_deref().is_some_and(digest))
            {
                return Err(format!("Invalid input record {path:?}."));
            }
        }
        for artifact in &self.artifacts {
            if !relative(&artifact.path) || !digest(&artifact.sha256) {
                return Err(format!("Invalid artifact record {:?}.", artifact.path));
            }
        }
        for (claim, answer) in selected.iter().zip(&self.claims) {
            let unit = project.unit(&claim.units[0]);
            if answer.name != claim.name
                || answer.owner != claim.owner
                || answer.kind != claim.kind
                || answer.units != claim.units
                || answer.source.file != unit.source
                || answer.statement.trim().is_empty()
                || answer.source.line.unwrap_or(0) == 0 && answer.verdict != Verdict::Unknown
            {
                return Err(format!("The evidence disagrees with claim {}.", claim.name));
            }
            for (names, pool) in [(&answer.inputs, &inputs), (&answer.artifacts, &artifacts), (&answer.tools, &tools)] {
                if !unique(names.iter().map(String::as_str))?.is_subset(pool) {
                    return Err(format!("Missing evidence reference for {}.", claim.name));
                }
            }
            if !self.calls.iter().any(|call| call["engine"] == unit.engine && unit.target.as_ref().is_none_or(|t| call["target"] == *t)) {
                return Err(format!("No matching engine call for {}.", claim.name));
            }
            if matches!(answer.verdict, Verdict::Proved | Verdict::Refuted) {
                let required = claim.units.iter().map(|n| &project.unit(n).source).chain(&claim.spec).chain(&claim.proof);
                if answer.artifacts.is_empty()
                    || answer.tools.is_empty()
                    || required
                        .into_iter()
                        .any(|file| !answer.inputs.contains(file) || !self.inputs.iter().any(|i| &i.path == file && !i.absent && i.listing.is_none()))
                {
                    return Err(format!("Incomplete evidence for {}.", claim.name));
                }
            }
        }
        Ok(())
    }

    pub fn sources(&self) -> BTreeMap<&str, &str> {
        self.inputs
            .iter()
            .filter(|i| !i.absent && i.listing.is_none() && !i.path.contains(':'))
            .filter_map(|i| Some((i.path.as_str(), i.sha256.as_deref()?)))
            .collect()
    }

    pub fn current(&self, root: &Path, overlay: Option<&Path>, out: &Path) -> Result<(), String> {
        for (file, expected) in self.sources() {
            if sha256(&read(source(root, overlay, file)?, file)?) != expected {
                return Err(format!("Stale input {file}. Check again."));
            }
        }
        for input in self.inputs.iter().filter(|i| i.absent && !i.path.contains(':')) {
            let dir = source(root, overlay, &input.path)?;
            if dir.join(&input.path).try_exists().map_err(|e| e.to_string())? {
                return Err(format!("A new input appeared at {}. Check again.", input.path));
            }
        }
        for artifact in &self.artifacts {
            if sha256(&read(out, &artifact.path)?) != artifact.sha256 {
                return Err(format!("Stale or damaged artifact {}.", artifact.path));
            }
        }
        Ok(())
    }
}
