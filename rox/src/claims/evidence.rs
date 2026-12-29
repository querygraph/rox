//! Rat checks proofs and provenance. Rox refuses to present a different
//! selection, snapshot or set of artifacts as the answer to its request.
use super::project::{Claim, Project, relative};
use crate::rules::sha256;
use grotto_verdicts::Verdict;
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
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
    #[serde(default)]
    pub asked: Vec<grotto_verdicts::Asked>,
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
#[serde(deny_unknown_fields)]
pub(super) struct Witness {
    pub inputs: BTreeMap<String, String>,
    pub results: Option<BTreeMap<String, String>>,
    pub returned: Option<BTreeMap<String, String>>,
    pub traps: Option<bool>,
    pub checked_by: Vec<String>,
}

fn digest(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

impl Input {
    fn local(&self) -> bool {
        !self.path.starts_with("toolchain:") && !self.path.starts_with("supplied:")
    }

    /// Some records keep an engine's original supplied:UNIT/FILE names.
    /// They describe artifacts handed across by Rat, never project files.
    fn supplied<'a>(&'a self, project: &Project, artifacts: &[File]) -> Option<(&'a str, &'a str)> {
        let (unit, file) = self.path.strip_prefix("supplied:")?.split_once('/')?;
        if self.absent
            || self.listing.is_some()
            || !relative(file)
            || file.contains('/')
            || !project.unit.iter().any(|u| u.name == unit)
            || !artifacts.iter().any(|a| a.path.rsplit('/').next() == Some(file) && Some(&a.sha256) == self.sha256.as_ref())
        {
            return None;
        }
        Some((unit, file))
    }
}

fn measured(tool: &Value) -> bool {
    ["sha256", "blake2b256"].iter().any(|key| tool[key].as_str().is_some_and(digest))
        || tool["image"].as_str().and_then(|s| s.strip_prefix("sha256:")).is_some_and(digest)
}

// Rat owns the snapshot. Before displaying it, account for a file opened,
// created or removed while the editor was waiting, including in an overlay.
fn listing(root: &Path, overlay: Option<&Path>, folder: &str, suffix: &str) -> Result<String, String> {
    fn visit(dir: &Path, prefix: &str, suffix: &str, files: &mut BTreeSet<String>) -> Result<(), String> {
        for item in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
            let item = item.map_err(|e| e.to_string())?;
            let kind = item.file_type().map_err(|e| e.to_string())?;
            let name = item.file_name().into_string().map_err(|_| "Invalid filename in listing.")?;
            if kind.is_symlink() || !relative(&name) {
                return Err(format!("Unsupported name or link in input listing: {name}."));
            }
            if kind.is_dir() {
                visit(&item.path(), &format!("{prefix}{name}/"), suffix, files)?;
            } else if kind.is_file() && name.ends_with(suffix) {
                files.insert(format!("{prefix}{name}\n"));
            }
        }
        Ok(())
    }
    let mut names = BTreeSet::new();
    for base in std::iter::once(root).chain(overlay) {
        let mut dir = base.to_owned();
        let mut found = true;
        for part in folder.split('/').filter(|s| *s != ".") {
            dir.push(part);
            match dir.symlink_metadata() {
                Ok(m) if m.is_dir() => (),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    found = false;
                    break;
                }
                _ => return Err(format!("Expected a folder in the project at {folder}.")),
            }
        }
        if found {
            visit(&dir, "", suffix, &mut names)?;
        }
    }
    Ok(sha256(names.into_iter().collect::<String>().as_bytes()))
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
    // Lox 9555ea1 may overlook thread-local state and attributes on
    // functions or their callees. Its report cannot rule those out. Only
    // the reviewed packing example and its two header tests are in scope
    // until the replacement Lox and Box have passed the joint checks.
    // These hashes restrict eligibility. Rat still has to prove the claim.
    fn reviewed_cpp(&self, name: &str, symbol: &str, file: &str) -> bool {
        const PACKING: &str = "348ec6ed18c1a244e7e28488f9479b0315a529dda6ded5ba02b624018425b1b8";
        const WITH_INCLUDE: &str = "c192565e1d5f33677acf4dcae4a4990b7ffe87bce482f2fb31d5d48d9ea91c87";
        const HEADER: &str = "7caa28975fe1b9a460e3c80953202c9e3c1edf1f2b65e386c2a55228c4160999";
        let sources = self.sources();
        if symbol != "FK::under" || file != "bridge/under.cpp" {
            return false;
        }
        for call in self.calls.iter().filter(|c| c["engine"] == "lox" && c["units"].as_array().is_some_and(|units| units.iter().any(|u| u == name))) {
            if call["operation"] != "model"
                || !call["search"].as_array().is_some_and(Vec::is_empty)
                || !(call["flags"].as_array().is_some_and(Vec::is_empty) || call["flags"] == serde_json::json!(["--project-root", ".", "--only", "FK::under"]))
            {
                return false;
            }
        }
        match sources.get(file).copied() {
            Some(PACKING) => true,
            Some(WITH_INCLUDE) => match sources.get("bridge/packing.hpp") {
                Some(local) => *local == HEADER,
                None => self.inputs.iter().any(|i| i.path == "bridge/packing.hpp" && i.absent) && sources.get("packing.hpp").copied() == Some(HEADER),
            },
            _ => false,
        }
    }

    pub fn validate(&self, project: &Project, run: &Run, selected: &[&Claim], manifest: &str) -> Result<(), String> {
        if self.format != "evidence-1" || self.manifest != "rox.toml" || self.selection != run.selection || self.claims.len() != selected.len() {
            return Err("Evidence does not cover the requested claims exactly once.".into());
        }
        let inputs = unique(self.inputs.iter().map(|i| i.path.as_str()))?;
        let artifacts = unique(self.artifacts.iter().map(|a| a.path.as_str()))?;
        let tools = unique(self.tools.iter().map(|t| t["name"].as_str().unwrap_or_default()))?;
        if self.tools.iter().any(|tool| !measured(tool)) {
            return Err("Missing or malformed tool identity.".into());
        }
        if self.calls.is_empty()
            || self.calls.iter().any(|call| {
                call["target"].as_str().is_none_or(str::is_empty)
                    || call["engine"].as_str().is_none_or(str::is_empty)
                    || call["units"].as_array().is_none_or(Vec::is_empty)
            })
        {
            return Err("Missing per-engine build target.".into());
        }
        if !self.inputs.iter().any(|i| i.path == "rox.toml" && i.sha256.as_deref() == Some(&sha256(manifest.as_bytes()))) {
            return Err("The evidence is for a different rox.toml.".into());
        }
        for input in &self.inputs {
            let path = &input.path;
            let toolchain = path.strip_prefix("toolchain:").is_some_and(relative);
            if !(relative(path) || toolchain || input.supplied(project, &self.artifacts).is_some() || path == "." && input.listing.is_some())
                || input.listing.as_ref().is_some_and(|s| s.is_empty() || s.contains(['/', '\\', '\0', '\n', '\r']))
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
            for input in self.inputs.iter().filter(|i| i.path.starts_with("supplied:") && answer.inputs.contains(&i.path)) {
                let (supplier, file) = input.supplied(project, &self.artifacts).ok_or("Unidentified supplied file.")?;
                if !claim.units.iter().skip(1).any(|u| u == supplier)
                    || !self
                        .artifacts
                        .iter()
                        .any(|a| answer.artifacts.contains(&a.path) && a.path.rsplit('/').next() == Some(file) && Some(&a.sha256) == input.sha256.as_ref())
                {
                    return Err(format!("{} lacks the matching supplied artifact for {}.", claim.name, input.path));
                }
            }
            for name in &claim.units {
                let subject = project.unit(name);
                if !self.calls.iter().any(|call| {
                    call["engine"] == subject.engine
                        && call["units"].as_array().is_some_and(|units| units.iter().any(|u| *u == *name))
                        && subject.target.as_ref().is_none_or(|t| call["target"] == *t)
                }) {
                    return Err(format!("No matching engine call for {} in {}.", subject.name, claim.name));
                }
                if answer.verdict == Verdict::Proved && subject.engine == "lox" && !self.reviewed_cpp(name, &subject.symbol, &subject.source) {
                    return Err(format!(
                        "Withholding {}. Only the reviewed FK::under example is in scope pending the Lox and Box update. Check other claims separately.",
                        claim.name
                    ));
                }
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
        self.inputs.iter().filter(|i| !i.absent && i.listing.is_none() && i.local()).filter_map(|i| Some((i.path.as_str(), i.sha256.as_deref()?))).collect()
    }

    pub fn current(&self, root: &Path, overlay: Option<&Path>, out: &Path) -> Result<(), String> {
        for (file, expected) in self.sources() {
            if sha256(&read(source(root, overlay, file)?, file)?) != expected {
                return Err(format!("Stale input {file}. Check again."));
            }
        }
        for input in self.inputs.iter().filter(|i| i.local()) {
            if let Some(suffix) = &input.listing {
                if Some(listing(root, overlay, &input.path, suffix)?) != input.sha256 {
                    return Err(format!("The input listing changed under {}. Check again.", input.path));
                }
            } else if input.absent {
                let dir = source(root, overlay, &input.path)?;
                match dir.join(&input.path).symlink_metadata() {
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                    _ => return Err(format!("A new input appeared at {}. Check again.", input.path)),
                }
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
