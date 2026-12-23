//! Ask Cargo which crates a package uses, with the versions and features that its lock file fixes.
//!
//! This writes nothing in the project, uses no network, and runs no build script.

use crate::Unavailable;
use crate::krate::resolve;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const TARGET: &str = "x86_64-unknown-linux-gnu"; // what Rattle builds for

#[derive(Debug)]
pub struct Found {
    pub name: String,
    pub library: Option<String>,
    pub root: Option<PathBuf>,
    pub edition: String,
    pub features: Vec<String>,
    pub folder: PathBuf,
    /// Whether it is in this project, and not from a registry.
    pub near: bool,
    pub script: bool,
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
pub fn packages(manifest: &Path) -> Result<(Vec<Found>, PathBuf), Unavailable> {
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
    let mut graph = Graph { data: &data, found: vec![], ids: vec![], libraries: vec![] };
    graph.visit(text(&top["id"])).ok_or_else(odd)?;
    Ok((graph.found, PathBuf::from(text(&data["workspace_root"]))))
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn list(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

struct Graph<'a> {
    data: &'a Value,
    found: Vec<Found>,
    /// The id of each one in `found`.
    ids: Vec<&'a str>,
    /// The package that has each library's name.
    libraries: Vec<(String, String)>,
}

impl<'a> Graph<'a> {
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
        let copy = if folder.join(crate::roxify::RECORD).exists() { " (roxified)" } else { "" };
        let name = format!("{} {}{copy}", text(&package["name"]), text(&package["version"]));
        let library = target("lib").or(target("rlib"));
        let mut unread = String::new();
        if !is_top {
            if target("proc-macro").is_some() {
                unread = "it is a procedural macro, and Rattle has none".to_string();
            } else if let Some(library) = library {
                let called = text(&library["name"]);
                match self.libraries.iter().find(|(n, _)| n == called) {
                    Some((_, other)) if *other != name => unread = format!("{other} is used too, and Rox can take only one version of a crate"),
                    Some(_) => {}
                    None => self.libraries.push((called.to_string(), name.clone())),
                }
            } else {
                unread = "it has no library that Rox can read".to_string();
            }
        }
        let mut features: Vec<String> = list(&node["features"]).map(|f| text(f).to_string()).collect();
        features.sort();
        let (at, was_read) = (self.found.len(), unread.is_empty());
        self.ids.push(id);
        self.found.push(Found {
            name: name.clone(),
            library: library.map(|l| text(&l["name"]).to_string()),
            root: library.map(|l| PathBuf::from(text(&l["src_path"]))),
            edition: text(&package["edition"]).to_string(),
            features,
            folder,
            near: package["source"].is_null(),
            script: target("custom-build").is_some(),
            uses: vec![],
            unread,
        });
        for used in list(&node["deps"]) {
            if list(&used["dep_kinds"]).any(|kind| kind["kind"].is_null()) {
                let child = self.visit(text(&used["pkg"]))?;
                let called = text(&used["name"]);
                let each = &mut self.found[child];
                if each.unread.is_empty() && each.library.as_ref().is_some_and(|library| library != called) {
                    each.unread = format!("{name} calls it `{called}`, and Rox can't rename a crate yet");
                }
                self.found[at].uses.push((called.to_string(), child));
            }
        }
        if !is_top && was_read && self.found[at].uses.iter().any(|(_, child)| self.found[*child].unread.contains("procedural macro")) {
            self.found[at].unread = "it is built on procedural macros, and Rattle has none".to_string();
        }
        Some(at)
    }
}
