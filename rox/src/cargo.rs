//! Ask Cargo which crates a package uses, with the versions and features that its lock file fixes.
//!
//! This writes nothing in the project, uses no network, and runs no build script.

use crate::Unavailable;
use crate::conditions::TARGET;
use crate::krate::resolve;
use crate::report::Used;
use crate::scripts::{SET, Said};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug)]
pub struct Found {
    pub name: String,
    pub package: Used,
    pub library: Option<String>,
    pub root: Option<PathBuf>,
    pub edition: String,
    pub features: Vec<String>,
    pub folder: PathBuf,
    /// Whether it is in this project, and not from a registry.
    pub near: bool,
    pub script: bool,
    /// What its build script said, if it ran.
    pub said: Option<Said>,
    /// The name that it has for each crate that it uses, and that crate's index.
    pub uses: Vec<(String, usize)>,
    pub unread: String,
}

/// Whether a package needs another crate, when it has these features.
pub fn uses_others(manifest: &toml::Table, features: &[String]) -> bool {
    let words = |name: &String| manifest.get("features").and_then(|f| f.get(name)).and_then(|w| w.as_array()).cloned().unwrap_or_default();
    let mut turned_on: Vec<String> = features.to_vec();
    for word in features.iter().flat_map(words) {
        let word = word.as_str().unwrap_or_default();
        turned_on.push(word.strip_prefix("dep:").unwrap_or(word).split('/').next().unwrap_or_default().to_string());
    }
    let targets = manifest.get("target").and_then(|t| t.as_table()).into_iter().flat_map(|t| t.values());
    let tables = [manifest.get("dependencies")].into_iter().chain(targets.map(|t| t.get("dependencies")));
    tables.flatten().filter_map(|t| t.as_table()).flatten().any(|(name, each)| {
        let optional = each.get("optional").and_then(|o| o.as_bool()).unwrap_or(false);
        !optional || turned_on.contains(name)
    })
}

/// What Cargo says about a Cargo.toml: its package first, then what that uses, and the workspace's folder.
/// `said` has what the build scripts said, by the id of each package.
pub fn packages(manifest: &Path, said: &BTreeMap<String, Said>) -> Result<(Vec<Found>, PathBuf), Unavailable> {
    let folder = manifest.parent().unwrap_or(Path::new("/"));
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    let done = Command::new("cargo")
        .args(["metadata", "--locked", "--offline", "--format-version=1", &format!("--filter-platform={TARGET}")])
        .arg(format!("--manifest-path={}", manifest.display()))
        .current_dir(folder)
        .env("RUSTUP_AUTO_INSTALL", "0")
        .output()
        .map_err(|_| Unavailable(format!("{name} uses other crates, and Cargo isn't there to say which.")))?;
    if !done.status.success() {
        return Err(Unavailable(format!(
            "{name} uses other crates, and Cargo can't say which without writing or downloading. Run `cargo fetch` first.\n{}",
            String::from_utf8_lossy(&done.stderr).trim()
        )));
    }
    let odd = || Unavailable(format!("Cargo said something about {name} that Rox can't read."));
    let data: Value = serde_json::from_slice(&done.stdout).map_err(|_| odd())?;
    let packages = data["packages"].as_array().ok_or_else(odd)?;
    let top = packages.iter().find(|p| resolve(Path::new(text(&p["manifest_path"]))) == resolve(manifest)).ok_or_else(odd)?;
    let lock = std::fs::read_to_string(Path::new(text(&data["workspace_root"])).join("Cargo.lock")).unwrap_or_default();
    let lock = lock.parse().map_err(|_| odd())?;
    let mut graph = Graph { data: &data, said, lock, found: vec![], ids: vec![], libraries: vec![] };
    graph.visit(text(&top["id"])).ok_or_else(odd)?;
    Ok((graph.found, PathBuf::from(text(&data["workspace_root"]))))
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn list(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

/// Where a package comes from, without its address.
/// What Rox calls a package: its name and its version, and a word if `rox roxify` changed it.
pub fn called(name: &str, version: &str, folder: &Path) -> String {
    let copy = if folder.join(crate::roxify::RECORD).exists() { " (roxified)" } else { "" };
    format!("{name} {version}{copy}")
}

fn kind(source: &str) -> &'static str {
    match source {
        "" => "path",
        "registry+https://github.com/rust-lang/crates.io-index" | "sparse+https://index.crates.io/" => "crates.io",
        _ if source.starts_with("git+") => "git",
        _ => "registry",
    }
}

struct Graph<'a> {
    data: &'a Value,
    lock: toml::Table,
    said: &'a BTreeMap<String, Said>,
    found: Vec<Found>,
    /// The id of each one in `found`.
    ids: Vec<&'a str>,
    /// The name of each library so far.
    libraries: Vec<String>,
}

impl<'a> Graph<'a> {
    /// What the lock file has for the archive of a package.
    fn checksum(&self, package: &Value) -> Option<String> {
        let mut all = self.lock.get("package")?.as_array()?.iter();
        let is_it = |each: &toml::Value, key: &str| each.get(key).and_then(|v| v.as_str()) == package[key].as_str();
        let found = all.find(|each| ["name", "version", "source"].iter().all(|key| is_it(each, key)))?;
        Some(found.get("checksum")?.as_str()?.to_string())
    }

    fn visit(&mut self, id: &'a str) -> Option<usize> {
        if let Some(there) = self.ids.iter().position(|i| *i == id) {
            return Some(there);
        }
        let (data, is_top) = (self.data, self.ids.is_empty());
        let package = list(&data["packages"]).find(|p| p["id"] == id)?;
        let node = list(&data["resolve"]["nodes"]).find(|n| n["id"] == id)?;
        // The last target of a kind, as there is only one library.
        let target = |kind: &str| list(&package["targets"]).filter(|t| list(&t["kind"]).any(|k| k == kind)).last();
        let folder = Path::new(text(&package["manifest_path"])).parent()?.to_path_buf();
        let changed = folder.join(crate::roxify::RECORD).exists();
        let about = Used {
            name: text(&package["name"]).to_string(),
            version: text(&package["version"]).to_string(),
            source: kind(text(&package["source"])),
            changed,
            checksum: self.checksum(package),
        };
        let name = called(text(&package["name"]), text(&package["version"]), &folder);
        let library = target("lib").or(target("rlib"));
        let mut unread = String::new();
        let mut called = library.map(|l| text(&l["name"]).to_string());
        if !is_top {
            if target("proc-macro").is_some() {
                unread = "it is a procedural macro, and Rattle has none".to_string();
            } else if let Some(called) = &mut called {
                // A second version needs another name. `Check` tells the crates that use it.
                if self.libraries.contains(called) {
                    let version: String = text(&package["version"]).chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
                    *called = format!("{called}_{version}");
                }
                if self.libraries.contains(called) {
                    unread = "another crate has its name and version".to_string();
                }
                self.libraries.push(called.clone());
            } else {
                unread = "it has no library that Rox can read".to_string();
            }
        }
        let mut features: Vec<String> = list(&node["features"]).map(|f| text(f).to_string()).collect();
        features.sort();
        let said = self.said.get(id).cloned();
        features.extend(said.iter().flat_map(|said| &said.cfgs).map(|cfg| format!("{SET}{cfg}")));
        let at = self.found.len();
        self.ids.push(id);
        self.found.push(Found {
            name: name.clone(),
            package: about,
            library: called,
            root: library.map(|l| PathBuf::from(text(&l["src_path"]))),
            edition: text(&package["edition"]).to_string(),
            features,
            folder,
            near: package["source"].is_null(),
            script: target("custom-build").is_some(),
            said,
            uses: vec![],
            unread,
        });
        for used in list(&node["deps"]) {
            if list(&used["dep_kinds"]).any(|kind| kind["kind"].is_null()) {
                let child = self.visit(text(&used["pkg"]))?;
                self.found[at].uses.push((text(&used["name"]).to_string(), child));
            }
        }
        Some(at)
    }
}
